use std::collections::HashSet;

use aycc_engine::web::{Failure, target};
use parsec::css::SelectorList;
use parsec::xpath::{Doc, Index, Item, NoExtensions, Value as XValue, XPath};
use parsec::{Document, NodeId};
use serde_json::{Number, Value};
use url::Url;

use super::{Record, html, public_url};

enum Query {
    Css(SelectorList, Option<String>),
    Path(XPath),
}

#[derive(Default)]
pub struct Selection {
    row: Option<Query>,
    columns: Vec<(String, Query)>,
}

fn query(expr: &str, xpath: bool) -> Result<Query, Failure> {
    if expr.trim().is_empty() || expr.len() > 512 {
        return Err(Failure::Invalid("expected a selector of 1 to 512 bytes"));
    }
    if xpath {
        return XPath::new(expr)
            .map(Query::Path)
            .map_err(|_| Failure::Invalid("invalid XPath"));
    }
    let (css, attr) = match expr.rsplit_once("::attr(") {
        Some((css, name)) => {
            let name = name
                .strip_suffix(')')
                .filter(|name| !name.is_empty())
                .ok_or(Failure::Invalid("invalid CSS attribute"))?;
            (css, Some(name.to_owned()))
        }
        None => (expr, None),
    };
    Ok(Query::Css(
        SelectorList::parse(css).map_err(|_| Failure::Invalid("invalid CSS selector"))?,
        attr,
    ))
}

fn eval<'a>(path: &XPath, doc: Doc<'a>, row: NodeId) -> Result<XValue<'a>, Failure> {
    path.evaluate_within(doc, row, &[], &[], &NoExtensions, 1 << 22)
        .map_err(|_| Failure::Invalid("XPath evaluation failed or exceeded work limit"))
}

impl Selection {
    /// Column syntax is `name=expression`. Compile before making a request.
    pub fn compile(
        row: Option<&str>,
        row_xpath: Option<&str>,
        css: &[String],
        xpath: &[String],
    ) -> Result<Self, Failure> {
        let row = match (row, row_xpath) {
            (None, None) => None,
            (Some(expr), None) => Some(query(expr, false)?),
            (None, Some(expr)) => Some(query(expr, true)?),
            _ => return Err(Failure::Invalid("choose one row selector")),
        };
        if matches!(row, Some(Query::Css(_, Some(_)))) {
            return Err(Failure::Invalid("a row must select elements"));
        }
        let mut columns = Vec::new();
        let mut names = HashSet::new();
        for (expressions, path) in [(css, false), (xpath, true)] {
            for expression in expressions {
                let (name, expr) = expression
                    .split_once('=')
                    .ok_or(Failure::Invalid("expected name=selector"))?;
                if name.is_empty()
                    || name.len() > 64
                    || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || !names.insert(name)
                    || columns.len() >= 32
                {
                    return Err(Failure::Invalid("expected up to 32 distinct field names"));
                }
                columns.push((name.into(), query(expr, path)?));
            }
        }
        Ok(Self { row, columns })
    }

    pub fn is_empty(&self) -> bool {
        self.row.is_none() && self.columns.is_empty()
    }

    pub(super) fn records(&self, doc: &Document, url: &Url) -> Result<Vec<Record>, Failure> {
        let base = html::base(doc, url)?;
        let root = doc.root();
        let index = Index::build(doc, &[root]);
        let view = Doc::html(doc, &index);
        let rows = match &self.row {
            None => vec![root],
            Some(Query::Css(css, _)) => css.select(doc, root),
            Some(Query::Path(path)) => {
                let XValue::Nodes(items) = eval(path, view, root)? else {
                    return Err(Failure::Invalid("XPath rows must be elements"));
                };
                items
                    .into_iter()
                    .map(|item| match item {
                        Item::Node(n) if doc.lower_name(n).is_some() => Ok(n),
                        _ => Err(Failure::Invalid("XPath rows must be elements")),
                    })
                    .collect::<Result<_, _>>()?
            }
        };
        if rows.is_empty() || rows.len() > 10_000 {
            return Err(Failure::Invalid("expected 1 to 10000 matching rows"));
        }
        let mut records = Vec::with_capacity(rows.len());
        let mut bytes = 0;
        for (i, row) in rows.into_iter().enumerate() {
            let mut record = Record::new();
            if self.columns.is_empty() {
                record.insert("text".into(), Value::from(html::text(doc, row)));
            }
            for (j, (name, query)) in self.columns.iter().enumerate() {
                let value =
                    field(query, doc, view, row, &base).map_err(|reason| Failure::Field {
                        row: i + 1,
                        column: j + 1,
                        reason,
                    })?;
                record.insert(name.clone(), value);
            }
            bytes += serde_json::to_vec(&record)
                .map_err(|_| Failure::Invalid("invalid row"))?
                .len();
            if bytes > 16 * 1024 * 1024 {
                return Err(Failure::Invalid("selected output exceeds 16 MiB"));
            }
            records.push(record);
        }
        Ok(records)
    }
}

fn field(
    query: &Query,
    doc: &Document,
    view: Doc<'_>,
    row: NodeId,
    base: &Url,
) -> Result<Value, &'static str> {
    let attribute = |key: &str, value: &str| {
        if matches!(key, "href" | "src") {
            let url = base.join(value).map_err(|_| "invalid reference")?;
            Ok(Value::from(public_url(
                &target(url.as_str()).map_err(|_| "unsupported reference")?,
            )))
        } else {
            Ok(Value::from(value))
        }
    };
    match query {
        Query::Css(css, name) => {
            let mut matches = css.select_iter(doc, row);
            let node = matches.next().ok_or("missing field")?;
            if matches.next().is_some() {
                return Err("multiple matches; narrow the selector");
            }
            match name {
                Some(key) => attribute(key, html::attr(doc, node, key).ok_or("missing attribute")?),
                None => Ok(Value::from(html::text(doc, node))),
            }
        }
        Query::Path(path) => match eval(path, view, row).map_err(|_| "XPath evaluation failed")? {
            XValue::Str(s) => Ok(Value::from(s.as_ref())),
            XValue::Bool(b) => Ok(Value::Bool(b)),
            XValue::Num(n) => Number::from_f64(n)
                .map(Value::Number)
                .ok_or("invalid number"),
            XValue::Nodes(items) => match items.as_slice() {
                [Item::Node(n)] => Ok(Value::from(html::text(doc, *n))),
                [Item::Attr { owner, index }] => {
                    let (name, value) = view.attr_at(*owner, *index);
                    attribute(name, value)
                }
                [] => Err("missing field"),
                _ => Err("expected one node or attribute"),
            },
        },
    }
}
