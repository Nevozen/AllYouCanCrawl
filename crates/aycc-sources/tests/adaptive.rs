use std::time::Duration;

use aycc_core::{Job, Limits, Resource, Source, SourceMode};
use aycc_engine::adaptive::{Method, Reason, Rejection, execute};
use aycc_engine::{Allowance, Failure, Response, Transport};
use aycc_sources::catalog::Catalog;

const VALID: &[u8] = br#"{"items":[{"id":0,"quantity":0}],"next":[]}"#;
const EMPTY: &[u8] = br#"{"items":[],"next":[]}"#;

struct Probe {
    status: u16,
    data: &'static [u8],
    calls: Vec<Allowance>,
}

impl Probe {
    fn new(status: u16, data: &'static [u8]) -> Self {
        Self {
            status,
            data,
            calls: Vec::new(),
        }
    }

    fn method<'a>(&'a mut self, source: &'a Source, cost: u64) -> Method<'a> {
        Method {
            source,
            cost,
            permitted: true,
            transport: self,
        }
    }
}

impl Transport for Probe {
    fn get(&mut self, _: u32, remaining: Allowance) -> Result<Response, Failure> {
        self.calls.push(remaining);
        Ok(Response {
            status: self.status,
            body: self.data.to_vec(),
        })
    }
}

fn job() -> Job<Catalog> {
    Job {
        source: Source {
            id: "catalog".into(),
            mode: SourceMode::Live,
        },
        schema: Catalog,
        limits: Limits {
            max_concurrency: 1,
            max_bytes: 4096,
            max_requests: 2,
            max_duration: Duration::from_secs(3),
        },
    }
}

#[test]
fn selects_lowest_permitted_cost_breaks_ties_in_order_and_never_substitutes_a_fixture() {
    let source = job().source;
    let offline = Source {
        mode: SourceMode::Fixture,
        ..source.clone()
    };
    let mut fixture = Probe::new(200, VALID);
    let mut disallowed = Probe::new(200, VALID);
    let mut expensive = Probe::new(200, VALID);
    let mut cheap = Probe::new(200, VALID);
    let mut equivalent = Probe::new(200, VALID);
    let result = execute(
        job(),
        &mut [
            expensive.method(&source, 9),
            fixture.method(&offline, 0),
            Method {
                permitted: false,
                ..disallowed.method(&source, 1)
            },
            cheap.method(&source, 2),
            equivalent.method(&source, 2),
        ],
        0,
        0,
        1,
    )
    .unwrap();
    assert_eq!(result.method, 3);
    assert_eq!(result.batch.usage.requests, 1);
    assert_eq!(
        result.rejections,
        [
            Rejection {
                method: 1,
                reason: Reason::SourceMismatch
            },
            Rejection {
                method: 2,
                reason: Reason::NotPermitted
            },
        ]
    );
    assert_eq!(cheap.calls.len(), 1);
    for probe in [fixture, disallowed, expensive, equivalent] {
        assert!(probe.calls.is_empty());
    }
}

#[test]
fn invalid_or_incomplete_results_spend_the_same_job_budget() {
    let source = job().source;
    for resource in [Resource::Requests, Resource::Bytes] {
        let mut task = job();
        if resource == Resource::Requests {
            task.limits.max_requests = 1;
        } else {
            task.limits.max_bytes = EMPTY.len() as u64;
        }
        let mut first = Probe::new(200, EMPTY);
        let mut next = Probe::new(200, VALID);
        let error = execute(
            task,
            &mut [first.method(&source, 0), next.method(&source, 1)],
            0,
            0,
            1,
        )
        .unwrap_err();
        assert_eq!(error.usage.requests, 1);
        assert_eq!(error.usage.bytes, EMPTY.len() as u64);
        assert_eq!(
            error.rejections[0].reason,
            Reason::RecordCount {
                expected: 1,
                actual: 0
            }
        );
        assert_eq!(
            error.rejections[1].reason,
            Reason::Failed {
                page: 0,
                reason: Failure::Limit(resource)
            }
        );
        assert!(next.calls.is_empty());
    }
}

#[test]
fn all_failed_methods_report_structured_reasons_and_remaining_limits() {
    let source = job().source;
    let mut invalid = Probe::new(200, b"payload-marker");
    let mut empty = Probe::new(200, EMPTY);
    let error = execute(
        job(),
        &mut [invalid.method(&source, 1), empty.method(&source, 2)],
        0,
        0,
        1,
    )
    .unwrap_err();
    assert_eq!(error.usage.requests, 2);
    assert_eq!(error.usage.peak_concurrency, 1);
    assert_eq!(
        error.rejections[0].reason,
        Reason::Failed {
            page: 0,
            reason: Failure::Malformed
        }
    );
    assert_eq!(
        error.rejections[1].reason,
        Reason::RecordCount {
            expected: 1,
            actual: 0
        }
    );
    assert_eq!(empty.calls[0].bytes, 4096 - invalid.data.len() as u64);
    assert!(empty.calls[0].time <= invalid.calls[0].time);
    assert!(!format!("{error:?}").contains("payload-marker"));
}

#[test]
fn denied_or_throttled_requests_do_not_trigger_alternatives() {
    let source = job().source;
    for status in [302, 401, 403, 429, 503] {
        let mut blocked = Probe::new(status, b"denied");
        let mut next = Probe::new(200, VALID);
        let error = execute(
            job(),
            &mut [blocked.method(&source, 1), next.method(&source, 2)],
            0,
            0,
            1,
        )
        .unwrap_err();
        assert_eq!(error.rejections.len(), 1);
        assert_eq!(
            error.rejections[0].reason,
            Reason::Failed {
                page: 0,
                reason: Failure::Status(status)
            }
        );
        assert!(next.calls.is_empty());
    }
}
