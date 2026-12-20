//! Web jobs are independent of the forecast and never read provider credentials.

use std::fmt;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use aycc_core::{Limits, Resource, Usage};
pub use aycc_engine::web::Failure;
use aycc_engine::web::{Document, Frontier, Session, target};
use aycc_store::snapshots::Snapshots;
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Map, Value};
use url::Url;

mod html;
mod json;
mod pagination;
mod prompt;
mod render;
mod schema;
mod selectors;
pub use json::Projection;
pub use pagination::Pagination;
pub use render::Render;
pub use schema::Schema;
pub use selectors::Selection;
#[cfg(test)]
mod tests;

pub type Record = Map<String, Value>;

pub struct Request {
    seed: Url,
    pub max_pages: usize,
    pub selection: Selection,
    pub projection: Projection,
    pub pagination: Pagination,
    pub render: Option<Render>,
    pub cache_dir: Option<PathBuf>,
    pub infer: bool,
    pub max_depth: u32,
    pub max_bytes: u64,
    pub timeout: Duration,
}

impl Request {
    pub fn new(input: &str) -> Result<Self, Failure> {
        Ok(Self {
            seed: target(input)?,
            max_pages: 1,
            selection: Selection::default(),
            projection: Projection::default(),
            pagination: Pagination::default(),
            render: None,
            cache_dir: None,
            infer: false,
            max_depth: 4,
            max_bytes: 4 * 1024 * 1024,
            timeout: Duration::from_secs(30),
        })
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub source_mode: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub refresh: Option<Refresh>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub schema: Option<Schema>,
    pub pages: Vec<Page>,
    pub discovery_limited: bool,
    pub requests: u64,
    pub bytes: u64,
    pub elapsed_ms: Option<u128>,
}

#[derive(Debug, Serialize)]
pub struct Refresh {
    pub written: usize,
    pub updated: usize,
    pub revalidated: usize,
    pub reused_bytes: u64,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub url: String,
    pub captured_at: Option<DateTime<Utc>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub revalidated_at: Option<DateTime<Utc>>,
    pub content_type: String,
    pub body_bytes: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rendered_bytes: Option<usize>,
    pub records: Vec<Record>,
}

#[derive(Debug)]
pub struct Error {
    pub reason: Failure,
    pub usage: Usage,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} ({} requests, {} bytes)",
            self.reason, self.usage.requests, self.usage.bytes
        )
    }
}

impl std::error::Error for Error {}

fn public_url(url: &Url) -> String {
    url[..url::Position::AfterPath].to_owned()
}

fn extract(
    request: &Request,
    url: &Url,
    media_type: &str,
    body: &[u8],
    captured_at: Option<SystemTime>,
    discovery: Option<(&mut Frontier, u32)>,
    started: Instant,
) -> Result<Page, Failure> {
    let raw = std::str::from_utf8(body).map_err(|_| Failure::Invalid("expected UTF-8 text"))?;
    let rendered = match &request.render {
        Some(worker) if media_type == "text/html" => Some(worker.run(
            raw,
            request.timeout.saturating_sub(started.elapsed()),
            request.max_bytes,
        )?),
        Some(_) => return Err(Failure::Invalid("rendering requires HTML")),
        None => None,
    };
    let raw = rendered.as_deref().unwrap_or(raw);
    let is_json = media_type == "application/json" || media_type.ends_with("+json");
    if request.projection.items.is_some() && !is_json {
        return Err(Failure::Invalid("JSON items require a JSON response"));
    }
    let records = match media_type {
        _ if is_json && request.selection.is_empty() => {
            let data = serde_json::from_str(raw).map_err(|_| Failure::Invalid("malformed JSON"))?;
            if let Some((queue, depth)) = discovery {
                request.pagination.json(&data, url, queue, depth)?;
            }
            let rows = if request.infer && request.projection.items.is_none() {
                schema::json_rows(&data)?
            } else {
                &data
            };
            request.projection.rows(rows)?
        }
        "text/html" | "application/xhtml+xml" => {
            let doc = html::parse(raw)?;
            if let Some((queue, depth)) = discovery {
                html::discover(&doc, url, queue, depth, &request.pagination)?;
            }
            if !request.selection.is_empty() {
                request.selection.records(&doc, url)?
            } else if request.infer || request.projection.needs_rows() {
                schema::html_rows(&doc, url)?
            } else {
                vec![html::overview(&doc, url)?]
            }
        }
        "text/plain" if request.selection.is_empty() && !request.pagination.explicit() => {
            vec![Record::from_iter([("text".into(), Value::from(raw))])]
        }
        _ => return Err(Failure::Invalid("unsupported content type")),
    };
    Ok(Page {
        url: public_url(url),
        captured_at: captured_at.map(Into::into),
        revalidated_at: None,
        content_type: media_type.into(),
        body_bytes: body.len(),
        rendered_bytes: rendered.as_ref().map(String::len),
        records: request.projection.project(records)?,
    })
}

/// The seed supplies URL context only. Imported data cannot trigger a live fetch.
pub fn replay(request: &Request, media_type: &str, body: &[u8]) -> Result<Report, Error> {
    let start = Instant::now();
    let bytes = body.len() as u64;
    let error = |reason| Error {
        reason,
        usage: Usage {
            bytes,
            elapsed: start.elapsed(),
            ..Usage::default()
        },
    };
    if bytes > request.max_bytes.min(4 * 1024 * 1024) {
        return Err(error(Failure::Limit(Resource::Bytes)));
    }
    if request.max_pages != 1 || request.pagination.explicit() {
        return Err(error(Failure::Invalid("offline input is a single page")));
    }
    if request.cache_dir.is_some() {
        return Err(error(Failure::Invalid(
            "offline input cannot use a live cache",
        )));
    }
    let page =
        extract(request, &request.seed, media_type, body, None, None, start).map_err(error)?;
    let pages = vec![page];
    let schema = request
        .infer
        .then(|| Schema::inspect(&pages))
        .transpose()
        .map_err(error)?;
    if start.elapsed() > request.timeout {
        return Err(error(Failure::Limit(Resource::Duration)));
    }
    Ok(Report {
        source_mode: "imported",
        refresh: None,
        schema,
        discovery_limited: false,
        pages,
        requests: 0,
        bytes,
        elapsed_ms: None,
    })
}

fn collect(
    request: &Request,
    mut fetch: impl FnMut(&Url) -> Result<Document, Failure>,
) -> Result<(Vec<Page>, bool), Failure> {
    let started = Instant::now();
    if request.render.is_some() && request.max_pages != 1 {
        return Err(Failure::Invalid("rendering requires a single page"));
    }
    let mut queue = Frontier::new(&request.seed, request.max_pages, request.max_depth)?;
    if request.pagination.explicit() && request.max_pages < 2 {
        return Err(Failure::Invalid(
            "pagination requires --max-pages of at least 2",
        ));
    }
    let mut pages = Vec::new();
    while let Some((url, depth)) = queue.pop() {
        let doc = fetch(&url)?;
        if !doc.follow && request.pagination.explicit() {
            return Err(Failure::Disallowed);
        }
        let discovery = (request.max_pages > 1 && doc.follow).then_some((&mut queue, depth));
        let now = SystemTime::now();
        let captured = doc.validator.as_ref().map_or(now, |v| v.captured_at);
        let mut page = extract(
            request,
            &url,
            &doc.media_type,
            &doc.body,
            Some(captured),
            discovery,
            started,
        )?;
        if doc.validator.is_some_and(|v| v.revalidated) {
            page.revalidated_at = Some(now.into());
        }
        pages.push(page);
    }
    Ok((pages, queue.limited()))
}

pub fn crawl(request: &Request) -> Result<Report, Error> {
    if request.cache_dir.is_some() && request.render.is_some() {
        return Err(Error {
            reason: Failure::Invalid("rendering cannot use the snapshot store"),
            usage: Usage::default(),
        });
    }
    let limits = Limits {
        max_requests: (request.max_pages as u64).saturating_add(1),
        max_bytes: request.max_bytes,
        max_concurrency: 1,
        max_duration: request.timeout,
    };
    let mut session = Session::new(&request.seed, limits);
    let mut cache = request
        .cache_dir
        .as_deref()
        .map(Snapshots::open)
        .transpose()
        .map_err(|reason| Error {
            reason,
            usage: session.usage(),
        })?;
    let (pages, discovery_limited) = collect(request, |url| match &mut cache {
        Some(store) => store.refresh(url, |prior| session.revalidate(url, prior)),
        None => session.get(url),
    })
    .map_err(|reason| Error {
        reason,
        usage: session.usage(),
    })?;
    let schema = request
        .infer
        .then(|| Schema::inspect(&pages))
        .transpose()
        .map_err(|reason| Error {
            reason,
            usage: session.usage(),
        })?;
    let error = |reason| Error {
        reason,
        usage: session.usage(),
    };
    session.remaining().map_err(error)?;
    let refresh = if let Some(store) = cache {
        Some(Refresh {
            updated: store.updated,
            revalidated: store.revalidated,
            reused_bytes: store.reused_bytes,
            written: store.commit().map_err(error)?,
        })
    } else {
        None
    };
    session.remaining().map_err(error)?;
    let usage = session.usage();
    Ok(Report {
        source_mode: "live",
        refresh,
        schema,
        pages,
        discovery_limited,
        requests: usage.requests,
        bytes: usage.bytes,
        elapsed_ms: Some(usage.elapsed.as_millis()),
    })
}
