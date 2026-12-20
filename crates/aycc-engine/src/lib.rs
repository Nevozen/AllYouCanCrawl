//! Bounded traversal for authorized paginated sources.

use std::collections::{BTreeMap, HashSet, VecDeque};
use std::time::{Duration, Instant};

use aycc_core::{Batch, FieldError, Job, Provenance, Resource, Schema, Usage};

pub mod adaptive;
pub mod web;

/// Page numbers, never destinations supplied by a response.
pub struct Page<T> {
    pub rows: Vec<T>,
    pub next: Vec<u32>,
}

pub trait Paginated: Schema {
    type Id: Ord;
    fn decode(&self, body: &[u8]) -> Option<Page<Self::Input>>;
    fn id(&self, record: &Self::Record) -> Self::Id;
}

#[derive(Debug, Clone, Copy)]
pub struct Allowance {
    pub bytes: u64,
    pub time: Duration,
}

pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
}

/// One request on the bound source, without retries or automatic redirects.
pub trait Transport {
    fn get(&mut self, page: u32, remaining: Allowance) -> Result<Response, Failure>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Limit(Resource),
    Depth,
    Transport,
    Status(u16),
    Malformed,
    InvalidRow(usize, FieldError),
    ConflictingRecord,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Error {
    pub page: u32,
    pub reason: Failure,
    pub usage: Usage,
}

/// Traverse breadth first and return records in key order. A limit never counts
/// as successful completion, even if part of the page graph was valid.
pub fn crawl<S: Paginated>(
    job: Job<S>,
    transport: &mut impl Transport,
    first: u32,
    max_depth: u32,
) -> Result<Batch<S::Record>, Error>
where
    S::Record: PartialEq,
{
    traverse(
        &job,
        transport,
        first,
        max_depth,
        Instant::now(),
        Usage::default(),
    )
}

fn traverse<S: Paginated>(
    job: &Job<S>,
    transport: &mut dyn Transport,
    first: u32,
    max_depth: u32,
    start: Instant,
    mut usage: Usage,
) -> Result<Batch<S::Record>, Error>
where
    S::Record: PartialEq,
{
    let mut queue = VecDeque::from([(first, 0)]);
    let mut scheduled = HashSet::from([first]);
    let mut records = BTreeMap::new();
    let limits = job.limits;
    let page_budget = limits.max_requests.saturating_sub(usage.requests);
    while let Some((page, depth)) = queue.pop_front() {
        let error = |reason, usage| Error {
            page,
            reason,
            usage: Usage {
                elapsed: start.elapsed(),
                ..usage
            },
        };
        if limits.max_concurrency == 0 {
            return Err(error(Failure::Limit(Resource::Concurrency), usage));
        }
        if usage.requests >= limits.max_requests {
            return Err(error(Failure::Limit(Resource::Requests), usage));
        }
        let remaining = Allowance {
            time: limits.max_duration.saturating_sub(start.elapsed()),
            bytes: limits.max_bytes - usage.bytes,
        };
        if remaining.time.is_zero() {
            return Err(error(Failure::Limit(Resource::Duration), usage));
        }
        if remaining.bytes == 0 {
            return Err(error(Failure::Limit(Resource::Bytes), usage));
        }
        usage.requests += 1;
        usage.peak_concurrency = 1;
        let response = transport
            .get(page, remaining)
            .map_err(|reason| error(reason, usage))?;
        usage.bytes = usage.bytes.saturating_add(response.body.len() as u64);
        if usage.bytes > limits.max_bytes {
            return Err(error(Failure::Limit(Resource::Bytes), usage));
        }
        if response.status != 200 {
            return Err(error(Failure::Status(response.status), usage));
        }
        let decoded = job
            .schema
            .decode(&response.body)
            .ok_or_else(|| error(Failure::Malformed, usage))?;
        for (row, input) in decoded.rows.into_iter().enumerate() {
            let record = job
                .schema
                .validate(input)
                .map_err(|e| error(Failure::InvalidRow(row + 1, e), usage))?;
            let key = job.schema.id(&record);
            if let Some(existing) = records.get(&key) {
                if *existing != record {
                    return Err(error(Failure::ConflictingRecord, usage));
                }
            } else {
                records.insert(key, record);
            }
        }
        for next in decoded.next {
            if !scheduled.insert(next) {
                continue;
            }
            if depth >= max_depth {
                return Err(error(Failure::Depth, usage));
            }
            if scheduled.len() as u64 > page_budget {
                return Err(error(Failure::Limit(Resource::Requests), usage));
            }
            queue.push_back((next, depth + 1));
        }
        if start.elapsed() > limits.max_duration {
            return Err(error(Failure::Limit(Resource::Duration), usage));
        }
    }
    let records = records.into_values().collect();
    usage.elapsed = start.elapsed();
    if usage.elapsed > limits.max_duration {
        return Err(Error {
            page: first,
            reason: Failure::Limit(Resource::Duration),
            usage,
        });
    }
    Ok(Batch {
        provenance: Provenance {
            source: job.source.clone(),
            captured_at: None,
        },
        records,
        usage,
    })
}
