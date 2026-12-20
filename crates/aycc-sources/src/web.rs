//! Web jobs are independent of the forecast and never read provider credentials.

use std::fmt;
use std::time::{Duration, Instant, SystemTime};

use aycc_core::{Limits, Resource, Usage};
use aycc_engine::web::{Failure, Session, target};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Map, Value};
use url::Url;

mod html;

pub type Record = Map<String, Value>;

pub struct Request {
    seed: Url,
    pub max_bytes: u64,
    pub timeout: Duration,
}

impl Request {
    pub fn new(input: &str) -> Result<Self, Failure> {
        Ok(Self {
            seed: target(input)?,
            max_bytes: 4 * 1024 * 1024,
            timeout: Duration::from_secs(30),
        })
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub source_mode: &'static str,
    pub pages: Vec<Page>,
    pub requests: u64,
    pub bytes: u64,
    pub elapsed_ms: Option<u128>,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub url: String,
    pub captured_at: Option<DateTime<Utc>>,
    pub content_type: String,
    pub body_bytes: usize,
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
    url: &Url,
    media_type: &str,
    body: &[u8],
    captured_at: Option<SystemTime>,
) -> Result<Page, Failure> {
    let raw = std::str::from_utf8(body).map_err(|_| Failure::Invalid("expected UTF-8 text"))?;
    let record = match media_type {
        "text/html" | "application/xhtml+xml" => html::overview(&html::parse(raw)?, url)?,
        "text/plain" => Record::from_iter([("text".into(), Value::from(raw))]),
        _ => return Err(Failure::Invalid("unsupported content type")),
    };
    Ok(Page {
        url: public_url(url),
        captured_at: captured_at.map(Into::into),
        content_type: media_type.into(),
        body_bytes: body.len(),
        records: vec![record],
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
    let page = extract(&request.seed, media_type, body, None).map_err(error)?;
    if start.elapsed() > request.timeout {
        return Err(error(Failure::Limit(Resource::Duration)));
    }
    Ok(Report {
        source_mode: "imported",
        pages: vec![page],
        requests: 0,
        bytes,
        elapsed_ms: None,
    })
}

pub fn crawl(request: &Request) -> Result<Report, Error> {
    let limits = Limits {
        max_requests: 2,
        max_bytes: request.max_bytes,
        max_concurrency: 1,
        max_duration: request.timeout,
    };
    let mut session = Session::new(&request.seed, limits);
    let doc = session.get(&request.seed).map_err(|reason| Error {
        reason,
        usage: session.usage(),
    })?;
    let page = extract(
        &request.seed,
        &doc.media_type,
        &doc.body,
        Some(SystemTime::now()),
    )
    .map_err(|reason| Error {
        reason,
        usage: session.usage(),
    })?;
    session.remaining().map_err(|reason| Error {
        reason,
        usage: session.usage(),
    })?;
    let usage = session.usage();
    Ok(Report {
        source_mode: "live",
        pages: vec![page],
        requests: usage.requests,
        bytes: usage.bytes,
        elapsed_ms: Some(usage.elapsed.as_millis()),
    })
}
