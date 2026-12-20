use std::time::Duration;

use aycc_core::{FieldError, Job, Limits, Resource, Source, SourceMode};
use aycc_engine::{Failure, crawl};
use aycc_sources::catalog::{Catalog, Item};
use support::{Local, Method};

mod support;

const METHODS: [Method; 2] = [Method::Minimal, Method::Spider];

fn job() -> Job<Catalog> {
    Job {
        source: Source {
            id: "test-catalog".into(),
            mode: SourceMode::Fixture,
        },
        schema: Catalog,
        limits: Limits {
            max_requests: 3,
            max_bytes: 4096,
            max_concurrency: 1,
            max_duration: Duration::from_secs(5),
        },
    }
}

fn pages(id: u32) -> (u16, String) {
    let body = match id {
        0 => r#"{"items":[{"id":2,"quantity":0}],"next":[1,1,0]}"#,
        1 => r#"{"items":[{"id":1,"quantity":5}],"next":[0,2]}"#,
        2 => r#"{"items":[{"id":2,"quantity":0},{"id":3,"quantity":7}],"next":[]}"#,
        _ => return (404, "not found".into()),
    };
    (200, body.into())
}

#[test]
fn both_transports_validate_the_same_distinct_records_and_fetch_each_page_once() {
    for method in METHODS {
        let mut site = Local::new(method, pages).unwrap();
        let batch = crawl(job(), &mut site, 0, 2).unwrap();
        assert_eq!(
            batch.records,
            [
                Item { id: 1, quantity: 5 },
                Item { id: 2, quantity: 0 },
                Item { id: 3, quantity: 7 },
            ]
        );
        assert_eq!(site.requests(), 3);
        assert_eq!(batch.usage.requests, 3);
        assert_eq!(
            batch.usage.bytes,
            (0..3).map(|i| pages(i).1.len() as u64).sum::<u64>()
        );
        assert_eq!(batch.usage.peak_concurrency, 1);
        let (sent, received) = site.traffic();
        assert!(sent > 0 && received > batch.usage.bytes);
    }
}

#[test]
fn caps_stop_requests_and_never_report_partial_success() {
    for method in METHODS {
        let mut site = Local::new(method, pages).unwrap();
        let mut task = job();
        task.limits.max_requests = 2;
        let error = crawl(task, &mut site, 0, 2).unwrap_err();
        assert_eq!(error.reason, Failure::Limit(Resource::Requests));
        assert_eq!(error.usage.requests, 2);
        assert_eq!(site.requests(), 2);
        assert_eq!(
            crawl(job(), &mut site, 0, 0).unwrap_err().reason,
            Failure::Depth
        );
        let mut task = job();
        task.limits.max_bytes = 10;
        assert_eq!(
            crawl(task, &mut site, 0, 2).unwrap_err().reason,
            Failure::Limit(Resource::Bytes)
        );
        assert_eq!(site.requests(), 4);
    }
}

#[test]
fn disconnect_never_retries_or_returns_a_successful_prefix() {
    for method in METHODS {
        let mut site = Local::new(method, |page| {
            if page == 1 {
                (0, String::new())
            } else {
                pages(page)
            }
        })
        .unwrap();
        let error = crawl(job(), &mut site, 0, 2).unwrap_err();
        assert_eq!(error.page, 1);
        assert_eq!(error.usage.requests, 2);
        assert_eq!(site.requests(), 2);
    }
}

#[test]
fn zero_limits_prevent_any_io() {
    let mut site = Local::new(Method::Minimal, pages).unwrap();
    for resource in [
        Resource::Requests,
        Resource::Bytes,
        Resource::Concurrency,
        Resource::Duration,
    ] {
        let mut task = job();
        match resource {
            Resource::Requests => task.limits.max_requests = 0,
            Resource::Bytes => task.limits.max_bytes = 0,
            Resource::Concurrency => task.limits.max_concurrency = 0,
            Resource::Duration => task.limits.max_duration = Duration::ZERO,
        }
        assert_eq!(
            crawl(task, &mut site, 0, 2).unwrap_err().reason,
            Failure::Limit(resource)
        );
    }
    assert_eq!(site.requests(), 0);
}

#[test]
fn conflicts_bad_fields_external_links_and_http_errors_fail_closed() {
    for (status, body, reason) in [
        (
            200,
            r#"{"items":[{"id":1,"quantity":0},{"id":1,"quantity":2}],"next":[]}"#,
            Failure::ConflictingRecord,
        ),
        (
            200,
            r#"{"items":[{"id":1}],"next":[]}"#,
            Failure::InvalidRow(1, FieldError::Missing("quantity")),
        ),
        (
            200,
            r#"{"items":[],"next":["https://example.invalid"]}"#,
            Failure::Malformed,
        ),
        (302, "moved", Failure::Status(302)),
        (429, "busy", Failure::Status(429)),
    ] {
        for method in METHODS {
            let mut site = Local::new(method, move |_| (status, body.into())).unwrap();
            assert_eq!(crawl(job(), &mut site, 0, 2).unwrap_err().reason, reason);
            assert_eq!(site.requests(), 1);
        }
    }
}
