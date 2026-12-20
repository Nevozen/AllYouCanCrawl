//! Web jobs are independent of the forecast and never read provider credentials.

use std::fmt;
use std::time::{Duration, SystemTime};

use aycc_core::{Limits, Usage};
use aycc_engine::web::{Failure, Session, target};
use chrono::{DateTime, Utc};
use serde::Serialize;
use serde_json::{Map, Value};
use url::Url;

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
    pub elapsed_ms: u128,
}

#[derive(Debug, Serialize)]
pub struct Page {
    pub url: String,
    pub captured_at: Option<DateTime<Utc>>,
    pub content_type: String,
    pub body_bytes: usize,
    pub records: Vec<Map<String, Value>>,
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
    let page = Page {
        url: public_url(&request.seed),
        captured_at: Some(SystemTime::now().into()),
        content_type: doc.media_type,
        body_bytes: doc.body.len(),
        records: vec![],
    };
    let usage = session.usage();
    Ok(Report {
        source_mode: "live",
        pages: vec![page],
        requests: usage.requests,
        bytes: usage.bytes,
        elapsed_ms: usage.elapsed.as_millis(),
    })
}
