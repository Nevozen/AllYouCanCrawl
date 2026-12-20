//! Shared, provider-independent types for AllYouCanCrawl.

use std::fmt;
use std::time::{Duration, SystemTime};

/// Workspace version reported by clients of the core library.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceMode {
    Fixture,
    Imported,
    Live,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    /// A public identifier, not a request URL or a credential.
    pub id: String,
    pub mode: SourceMode,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Provenance {
    pub source: Source,
    /// The original capture instant, never the time of a replay.
    pub captured_at: Option<SystemTime>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_requests: u64,
    pub max_bytes: u64,
    pub max_concurrency: usize,
    pub max_duration: Duration,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Usage {
    pub requests: u64,
    pub bytes: u64,
    pub peak_concurrency: usize,
    pub elapsed: Duration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resource {
    Requests,
    Bytes,
    Concurrency,
    Duration,
}

impl Limits {
    /// Caps are inclusive. A zero request budget permits offline work only.
    pub fn check(&self, usage: Usage) -> Result<(), Error> {
        let resource = if usage.requests > self.max_requests {
            Resource::Requests
        } else if usage.bytes > self.max_bytes {
            Resource::Bytes
        } else if usage.peak_concurrency > self.max_concurrency {
            Resource::Concurrency
        } else if usage.elapsed > self.max_duration {
            Resource::Duration
        } else {
            return Ok(());
        };
        Err(Error::LimitExceeded { resource, usage })
    }
}

/// Field names come from the schema, not the rejected payload.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldError {
    Missing(&'static str),
    Invalid(&'static str),
}

pub fn required<T>(name: &'static str, value: Option<T>) -> Result<T, FieldError> {
    value.ok_or(FieldError::Missing(name))
}

pub trait Schema {
    type Input;
    type Record;

    fn validate(&self, input: Self::Input) -> Result<Self::Record, FieldError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    LimitExceeded {
        resource: Resource,
        usage: Usage,
    },
    InvalidRecord {
        /// One-based position in the input batch.
        row: usize,
        reason: FieldError,
        usage: Usage,
    },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::LimitExceeded { resource, .. } => write!(f, "{resource:?} limit exceeded"),
            Self::InvalidRecord { row, reason, .. } => match reason {
                FieldError::Missing(name) => write!(f, "row {row}: missing field {name}"),
                FieldError::Invalid(name) => write!(f, "row {row}: invalid field {name}"),
            },
        }
    }
}

impl std::error::Error for Error {}

pub struct Job<S> {
    pub source: Source,
    pub schema: S,
    pub limits: Limits,
}

#[derive(Debug, PartialEq)]
pub struct Batch<T> {
    pub provenance: Provenance,
    pub records: Vec<T>,
    pub usage: Usage,
}

impl<S: Schema> Job<S> {
    /// Validate one bounded batch. Never return a successful prefix on error.
    pub fn validate(
        self,
        inputs: impl IntoIterator<Item = S::Input>,
        captured_at: Option<SystemTime>,
        usage: Usage,
    ) -> Result<Batch<S::Record>, Error> {
        self.limits.check(usage)?;
        let mut records = Vec::new();
        for (index, input) in inputs.into_iter().enumerate() {
            let record = self
                .schema
                .validate(input)
                .map_err(|reason| Error::InvalidRecord {
                    row: index + 1,
                    reason,
                    usage,
                })?;
            records.push(record);
        }
        Ok(Batch {
            provenance: Provenance {
                source: self.source,
                captured_at,
            },
            records,
            usage,
        })
    }
}
