//! Compare caller-approved ways of reading the same source under one budget.

use std::time::Instant;

use aycc_core::{Batch, Job, Source, Usage};

use crate::{Failure, Paginated, Transport, traverse};

pub struct Method<'a> {
    pub source: &'a Source,
    pub permitted: bool,
    /// Estimated cost of the complete job in the caller's common unit.
    pub cost: u64,
    pub transport: &'a mut dyn Transport,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Reason {
    NotPermitted,
    SourceMismatch,
    RecordCount { expected: usize, actual: usize },
    Failed { page: u32, reason: Failure },
}

#[derive(Debug, PartialEq, Eq)]
pub struct Rejection {
    /// Original input index; not a URL or a label taken from a response.
    pub method: usize,
    pub reason: Reason,
}

#[derive(Debug)]
pub struct Selection<R> {
    pub method: usize,
    pub batch: Batch<R>,
    pub rejections: Vec<Rejection>,
}

#[derive(Debug)]
pub struct NoMatch {
    pub rejections: Vec<Rejection>,
    pub usage: Usage,
}

/// Return the first complete, valid result in ascending cost order. Transport
/// failures, denial, throttling and exhausted limits are terminal, not retries.
pub fn execute<S: Paginated>(
    job: Job<S>,
    methods: &mut [Method<'_>],
    first: u32,
    max_depth: u32,
    expected_records: usize,
) -> Result<Selection<S::Record>, NoMatch>
where
    S::Record: PartialEq,
{
    let start = Instant::now();
    let mut usage = Usage::default();
    let mut rejections = Vec::new();
    let mut order: Vec<_> = (0..methods.len()).collect();
    order.sort_by_key(|&index| methods[index].cost);

    for index in order {
        let method = &mut methods[index];
        let reason = if !method.permitted {
            Reason::NotPermitted
        } else if method.source != &job.source {
            Reason::SourceMismatch
        } else {
            match traverse(&job, method.transport, first, max_depth, start, usage) {
                Ok(batch) if batch.records.len() == expected_records => {
                    return Ok(Selection {
                        method: index,
                        batch,
                        rejections,
                    });
                }
                Ok(batch) => {
                    usage = batch.usage;
                    Reason::RecordCount {
                        expected: expected_records,
                        actual: batch.records.len(),
                    }
                }
                Err(error) => {
                    usage = error.usage;
                    Reason::Failed {
                        page: error.page,
                        reason: error.reason,
                    }
                }
            }
        };
        let terminal = match reason {
            Reason::Failed { reason, .. } => !matches!(
                reason,
                Failure::Malformed | Failure::InvalidRow(..) | Failure::ConflictingRecord
            ),
            _ => false,
        };
        rejections.push(Rejection {
            method: index,
            reason,
        });
        if terminal {
            break;
        }
    }
    usage.elapsed = start.elapsed();
    Err(NoMatch { rejections, usage })
}
