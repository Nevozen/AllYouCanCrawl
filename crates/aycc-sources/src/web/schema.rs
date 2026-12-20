use std::collections::{BTreeMap, BTreeSet};

use aycc_engine::web::{Failure, target};
use parsec::{Document, css::SelectorList};
use serde::Serialize;
use serde_json::Value;
use url::Url;

use super::{Page, Record, html, public_url};

#[derive(Debug, Default, Serialize)]
pub struct Schema {
    pub rows: usize,
    pub fields: BTreeMap<String, Column>,
}

#[derive(Debug, Default, Serialize)]
pub struct Column {
    pub types: BTreeSet<&'static str>,
    pub present: usize,
    pub missing: usize,
    pub nulls: usize,
}

impl Schema {
    pub(super) fn inspect(pages: &[Page]) -> Result<Self, Failure> {
        let mut schema = Self::default();
        for row in pages.iter().flat_map(|p| &p.records) {
            schema.rows += 1;
            for (name, value) in row {
                let column = schema.fields.entry(name.clone()).or_default();
                column.present += 1;
                let kind = match value {
                    Value::Null => None,
                    Value::Bool(_) => Some("boolean"),
                    Value::Number(n) if n.is_f64() => Some("number"),
                    Value::Number(_) => Some("integer"),
                    Value::String(_) => Some("string"),
                    Value::Array(_) => Some("array"),
                    Value::Object(_) => Some("object"),
                };
                if let Some(kind) = kind {
                    column.types.insert(kind);
                } else {
                    column.nulls += 1;
                }
                if schema.fields.len() > 1024 {
                    return Err(Failure::Invalid("more than 1024 schema fields"));
                }
            }
        }
        for column in schema.fields.values_mut() {
            column.missing = schema.rows - column.present;
        }
        Ok(schema)
    }
}

pub(super) fn json_rows(root: &Value) -> Result<&Value, Failure> {
    let mut found = None;
    let mut pending = vec![root];
    while let Some(data) = pending.pop() {
        match data {
            Value::Object(obj) => pending.extend(obj.values()),
            Value::Array(rows) if rows.iter().any(Value::is_object) => {
                if found.is_some() {
                    return Err(Failure::Invalid("multiple JSON arrays; specify --items"));
                }
                found = Some(data);
            }
            _ => {}
        }
    }
    Ok(found.unwrap_or(root))
}

pub(super) fn html_rows(doc: &Document, url: &Url) -> Result<Vec<Record>, Failure> {
    let mut rows = html::select(
        doc,
        "[data-record],.product,[itemscope][itemtype$='/Product']",
    )?;
    if rows.is_empty() {
        rows = html::select(doc, "article")?;
    }
    if rows.is_empty() {
        return Ok(vec![html::overview(doc, url)?]);
    }
    if rows.len() > 10_000 {
        return Err(Failure::Invalid("too many candidate rows"));
    }
    let base = html::base(doc, url)?;
    let hints = SelectorList::parse("[itemprop],[data-field],.name,.price,.stock,.title,.author,.date,.content,.description,.sku")
        .map_err(|_| Failure::Invalid("invalid field hints"))?;
    let image =
        SelectorList::parse("img[src]").map_err(|_| Failure::Invalid("invalid image selector"))?;
    let mut records = Vec::new();
    let mut bytes = 0;
    for row in rows {
        let mut record = Record::new();
        for node in hints.select_iter(doc, row) {
            let Some(key) = html::attr(doc, node, "data-field")
                .or_else(|| html::attr(doc, node, "itemprop"))
                .or_else(|| {
                    html::attr(doc, node, "class")?
                        .split_ascii_whitespace()
                        .find(|c| {
                            matches!(
                                *c,
                                "name"
                                    | "price"
                                    | "stock"
                                    | "title"
                                    | "author"
                                    | "date"
                                    | "content"
                                    | "description"
                                    | "sku"
                            )
                        })
                })
            else {
                continue;
            };
            if key.is_empty()
                || key.len() > 64
                || !key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                continue;
            }
            let value = if matches!(key, "image" | "link" | "url")
                && let Some(src) =
                    html::attr(doc, node, "src").or_else(|| html::attr(doc, node, "href"))
            {
                let Some(link) = base
                    .join(src)
                    .ok()
                    .and_then(|url| target(url.as_str()).ok())
                else {
                    continue;
                };
                public_url(&link)
            } else {
                html::attr(doc, node, "content")
                    .or_else(|| html::attr(doc, node, "datetime"))
                    .map(str::to_owned)
                    .unwrap_or_else(|| html::text(doc, node))
            };
            if record.insert(key.to_owned(), Value::from(value)).is_some() {
                return Err(Failure::Invalid(
                    "ambiguous inferred field; use explicit selectors",
                ));
            }
        }
        if !record.contains_key("image")
            && let Some(node) = image.select_first(doc, row)
            && let Some(src) = html::attr(doc, node, "src")
            && let Ok(link) = base.join(src)
            && let Ok(link) = target(link.as_str())
        {
            record.insert("image".into(), Value::from(public_url(&link)));
        }
        if record.is_empty() {
            record.insert("text".into(), Value::from(html::text(doc, row)));
        }
        bytes += serde_json::to_vec(&record)
            .map_err(|_| Failure::Invalid("invalid row"))?
            .len();
        if bytes > 16 * 1024 * 1024 {
            return Err(Failure::Invalid("inferred output exceeds 16 MiB"));
        }
        records.push(record);
    }
    Ok(records)
}
