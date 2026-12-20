use std::collections::{HashSet, VecDeque};

use url::{Origin, Url};

use super::{Failure, target};

/// The seen set includes queued pages, so an individual document cannot
/// allocate an unbounded queue before the transport checks its request budget.
pub struct Frontier {
    origin: Origin,
    seen: HashSet<Url>,
    queue: VecDeque<(Url, u32)>,
    max_pages: usize,
    max_depth: u32,
    limited: bool,
}

impl Frontier {
    pub fn new(seed: &Url, max_pages: usize, max_depth: u32) -> Result<Self, Failure> {
        if !(1..=1000).contains(&max_pages) {
            return Err(Failure::Invalid("expected 1 to 1000 pages"));
        }
        Ok(Self {
            origin: seed.origin(),
            seen: HashSet::from([seed.clone()]),
            queue: VecDeque::from([(seed.clone(), 0)]),
            max_pages,
            max_depth,
            limited: false,
        })
    }

    pub fn pop(&mut self) -> Option<(Url, u32)> {
        self.queue.pop_front()
    }

    pub fn limited(&self) -> bool {
        self.limited
    }

    pub fn discover(&mut self, base: &Url, href: &str, depth: u32) {
        if href.len() > 4096 || href.trim().is_empty() || href.trim_start().starts_with('#') {
            return;
        }
        let Ok(url) = base.join(href) else { return };
        let Ok(url) = target(url.as_str()) else {
            return;
        };
        if url.origin() != self.origin || self.seen.contains(&url) {
            return;
        }
        if depth >= self.max_depth || self.seen.len() >= self.max_pages {
            self.limited = true;
            return;
        }
        self.seen.insert(url.clone());
        self.queue.push_back((url, depth + 1));
    }
}
