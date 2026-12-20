//! Bounded, memory-only revalidation. No stale-on-error or offline cache hits.

use std::collections::HashMap;

use aycc_core::{Batch, Job, Resource, Source};
use aycc_engine::{Allowance, Error, Failure, Paginated, Response, Transport, crawl};

pub struct Reply {
    pub response: Response,
    /// Set only when this representation is permitted to be retained and reused.
    pub cacheable_etag: Option<String>,
}

/// A single authorized origin, credential scope and representation. A different
/// origin, principal, or variant requires a separate instance.
pub trait Conditional {
    fn request(
        &mut self,
        page: u32,
        remaining: Allowance,
        if_none_match: Option<&str>,
    ) -> Result<Reply, Failure>;
}

struct Entry {
    tag: String,
    body: Vec<u8>,
}

impl Entry {
    fn size(&self) -> usize {
        self.tag.len() + self.body.len()
    }
}

pub struct Cache<T> {
    origin: T,
    source: Option<Source>,
    entries: HashMap<u32, Entry>,
    capacity: usize,
    retained: usize,
}

impl<T: Conditional> Cache<T> {
    /// Capacity counts body and validator bytes, not allocator overhead.
    pub fn new(origin: T, capacity: usize) -> Self {
        Self {
            origin,
            source: None,
            entries: HashMap::new(),
            capacity,
            retained: 0,
        }
    }

    pub fn origin(&self) -> &T {
        &self.origin
    }

    pub fn retained_bytes(&self) -> usize {
        self.retained
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.retained = 0;
    }

    pub fn crawl<S: Paginated>(
        &mut self,
        job: Job<S>,
        first: u32,
        max_depth: u32,
    ) -> Result<Batch<S::Record>, Error>
    where
        S::Record: PartialEq,
    {
        if self.source.as_ref() != Some(&job.source) {
            self.clear();
            self.source = Some(job.source.clone());
        }
        let batch = crawl(job, &mut Session(self), first, max_depth);
        if batch.is_err() {
            // A failed traversal may have populated entries before validation.
            self.clear();
        }
        batch
    }
}

fn strong_tag(tag: &str) -> bool {
    let bytes = tag.as_bytes();
    (2..=256).contains(&bytes.len())
        && bytes[0] == b'"'
        && bytes[bytes.len() - 1] == b'"'
        && bytes[1..bytes.len() - 1]
            .iter()
            .all(|b| b.is_ascii_graphic() && *b != b'"')
}

struct Session<'a, T>(&'a mut Cache<T>);

impl<T: Conditional> Transport for Session<'_, T> {
    fn get(&mut self, page: u32, remaining: Allowance) -> Result<Response, Failure> {
        let cache = &mut self.0;
        let entry = cache.entries.get(&page);
        let tag = entry.map(|value| value.tag.as_str());
        let Reply {
            response,
            cacheable_etag,
        } = cache.origin.request(page, remaining, tag)?;
        if response.status == 304 {
            let Some(entry) = entry else {
                return Err(Failure::Status(304));
            };
            if cacheable_etag.as_deref() != tag || !response.body.is_empty() {
                return Err(Failure::Status(304));
            }
            if entry.body.len() as u64 > remaining.bytes {
                return Err(Failure::Limit(Resource::Bytes));
            }
            return Ok(Response {
                status: 200,
                body: entry.body.clone(),
            });
        }
        if let Some(old) = cache.entries.remove(&page) {
            cache.retained -= old.size();
        }
        if response.status == 200
            && response.body.len() as u64 <= remaining.bytes
            && let Some(tag) = cacheable_etag.filter(|value| strong_tag(value))
            && tag.len() + response.body.len() <= cache.capacity - cache.retained
        {
            let entry = Entry {
                tag,
                body: response.body.clone(),
            };
            cache.retained += entry.size();
            cache.entries.insert(page, entry);
        }
        Ok(response)
    }
}
