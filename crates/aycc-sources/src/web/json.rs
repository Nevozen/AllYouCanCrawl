use std::collections::HashSet;

use aycc_engine::web::Failure;
use serde_json::Value;

use super::{Record, prompt};

#[derive(Default)]
pub struct Projection {
    pub(super) items: Option<String>,
    fields: Vec<(String, String)>,
    natural: bool,
}

pub(super) fn pointer(path: &str) -> Result<(), Failure> {
    if !path.starts_with('/')
        || path.len() > 512
        || path
            .split('~')
            .skip(1)
            .any(|part| !part.starts_with(['0', '1']))
    {
        return Err(Failure::Invalid("expected a JSON Pointer starting with /"));
    }
    Ok(())
}

impl Projection {
    pub fn from_prompt(items: Option<&str>, prompt: &str) -> Result<Self, Failure> {
        let mut projection = Self::new(items, &prompt::fields(prompt)?)?;
        projection.natural = true;
        Ok(projection)
    }

    pub fn new(items: Option<&str>, fields: &[String]) -> Result<Self, Failure> {
        if let Some(path) = items {
            pointer(path)?;
        }
        let mut names = HashSet::new();
        let mut columns = Vec::new();
        for field in fields {
            let field = field.trim();
            let (name, path) = match field.split_once('=') {
                Some((name, path)) => {
                    pointer(path)?;
                    (name, path.to_owned())
                }
                None => (field, format!("/{field}")),
            };
            if name.is_empty()
                || name.len() > 64
                || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                || !names.insert(name)
                || columns.len() >= 32
            {
                return Err(Failure::Invalid("expected up to 32 distinct field names"));
            }
            columns.push((name.to_owned(), path));
        }
        Ok(Self {
            items: items.map(str::to_owned),
            fields: columns,
            natural: false,
        })
    }

    pub(super) fn needs_rows(&self) -> bool {
        self.fields.iter().any(|(_, path)| {
            !matches!(
                path.split('/').nth(1),
                Some("title" | "description" | "language" | "text" | "images" | "tables")
            )
        })
    }

    pub(super) fn rows(&self, data: &Value) -> Result<Vec<Record>, Failure> {
        let data = if let Some(path) = &self.items {
            data.pointer(path)
                .ok_or(Failure::Invalid("JSON items not found"))?
        } else {
            data
        };
        let rows = match data {
            Value::Array(rows) => rows.as_slice(),
            Value::Object(_) => std::slice::from_ref(data),
            _ => return Err(Failure::Invalid("expected an object or array of objects")),
        };
        if rows.is_empty() || rows.len() > 10_000 {
            return Err(Failure::Invalid("expected 1 to 10000 JSON records"));
        }
        rows.iter()
            .map(|row| {
                row.as_object().cloned().ok_or(Failure::Invalid(
                    "expected every JSON record to be an object",
                ))
            })
            .collect()
    }

    pub(super) fn project(&self, rows: Vec<Record>) -> Result<Vec<Record>, Failure> {
        if self.fields.is_empty() {
            return Ok(rows);
        }
        let mut result = Vec::with_capacity(rows.len());
        let mut bytes = 0;
        for (i, row) in rows.into_iter().enumerate() {
            let source = Value::Object(row);
            let mut record = Record::new();
            for (j, (name, path)) in self.fields.iter().enumerate() {
                let value = if self.natural {
                    prompt::lookup(&source, name)?
                } else {
                    source.pointer(path)
                }
                .filter(|value| !value.is_null())
                .ok_or(Failure::Field {
                    row: i + 1,
                    column: j + 1,
                    reason: "missing or null field",
                })?;
                bytes += value.to_string().len() + name.len();
                if bytes > 16 * 1024 * 1024 {
                    return Err(Failure::Invalid("selected output exceeds 16 MiB"));
                }
                record.insert(name.clone(), value.clone());
            }
            result.push(record);
        }
        Ok(result)
    }
}
