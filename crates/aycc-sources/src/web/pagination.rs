use aycc_engine::web::{Failure, Frontier};
use parsec::css::SelectorList;
use serde_json::Value;
use url::Url;

use super::json::pointer;

#[derive(Default)]
pub enum Pagination {
    #[default]
    Links,
    Next(SelectorList),
    Json {
        path: String,
        parameter: Option<String>,
    },
}

impl Pagination {
    pub fn new(next: Option<&str>, cursor: Option<&str>) -> Result<Self, Failure> {
        match next {
            Some(path) if path.starts_with('/') => {
                pointer(path)?;
                if cursor.is_some_and(|name| {
                    name.is_empty()
                        || name.len() > 64
                        || !name
                            .bytes()
                            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                }) {
                    return Err(Failure::Invalid("invalid cursor parameter name"));
                }
                Ok(Self::Json {
                    path: path.to_owned(),
                    parameter: cursor.map(str::to_owned),
                })
            }
            _ if cursor.is_some() => Err(Failure::Invalid("a cursor requires a JSON next pointer")),
            Some(css) if css.len() <= 512 => Ok(Self::Next(
                SelectorList::parse(css).map_err(|_| Failure::Invalid("invalid next selector"))?,
            )),
            Some(_) => Err(Failure::Invalid("next selector exceeds 512 bytes")),
            None => Ok(Self::Links),
        }
    }

    pub(super) fn explicit(&self) -> bool {
        !matches!(self, Self::Links)
    }

    pub(super) fn json(
        &self,
        data: &Value,
        url: &Url,
        queue: &mut Frontier,
        depth: u32,
    ) -> Result<(), Failure> {
        let (path, parameter) = match self {
            Self::Links => return Ok(()),
            Self::Next(_) => return Err(Failure::Invalid("expected HTML pagination")),
            Self::Json { path, parameter } => (path, parameter),
        };
        let token = match data.pointer(path) {
            Some(Value::Null) => return Ok(()),
            Some(Value::String(s)) if s.is_empty() => return Ok(()),
            Some(Value::String(s)) if s.len() <= 2048 => s,
            _ => return Err(Failure::Invalid("missing or invalid next value")),
        };
        let next = if let Some(name) = parameter {
            // A cursor is opaque data, never a destination or extra query pairs.
            let mut next = url.clone();
            next.set_query(None);
            next.query_pairs_mut()
                .extend_pairs(url.query_pairs().filter(|(key, _)| key != name))
                .append_pair(name, token);
            next
        } else {
            url.join(token)
                .map_err(|_| Failure::Invalid("invalid next URL"))?
        };
        queue.paginate(&next, depth)
    }
}
