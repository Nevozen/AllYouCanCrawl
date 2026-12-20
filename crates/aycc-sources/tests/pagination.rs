use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use aycc_core::{FieldError, Job, Limits, Resource, Source, SourceMode};
use aycc_engine::adaptive::{self, Reason};
use aycc_engine::{Allowance, Failure, Response, crawl};
use aycc_sources::catalog::{Catalog, Item};
use aycc_store::{Cache, Conditional, Reply};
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
fn cheaper_catalog_fails_validation_before_the_complete_method_is_selected() {
    let mut minimal = Local::new(Method::Minimal, |_| {
        (200, r#"{"items":[{"id":9}],"next":[]}"#.into())
    })
    .unwrap();
    let mut spider = Local::new(Method::Spider, pages).unwrap();
    let mut task = job();
    task.limits.max_requests = 4;
    let source = task.source.clone();
    let selected = adaptive::execute(
        task,
        &mut [
            adaptive::Method {
                source: &source,
                cost: 3,
                permitted: true,
                transport: &mut spider,
            },
            adaptive::Method {
                source: &source,
                cost: 1,
                permitted: true,
                transport: &mut minimal,
            },
        ],
        0,
        2,
        3,
    )
    .unwrap();
    assert_eq!(selected.method, 0);
    assert_eq!(selected.batch.records.len(), 3);
    assert_eq!(selected.batch.provenance.source, source);
    assert_eq!(selected.batch.usage.requests, 4);
    assert_eq!(
        selected.batch.usage.bytes,
        minimal.payload() + spider.payload()
    );
    assert_eq!(selected.rejections.len(), 1);
    assert_eq!(selected.rejections[0].method, 1);
    assert_eq!(
        selected.rejections[0].reason,
        Reason::Failed {
            page: 0,
            reason: Failure::InvalidRow(1, FieldError::Missing("quantity")),
        }
    );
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
        assert_eq!(site.payload(), batch.usage.bytes);
    }
}

#[test]
fn revalidate_every_page_and_never_serve_stale_records_on_failure() {
    let version = Arc::new(AtomicUsize::new(0));
    let origin = Arc::clone(&version);
    let site = Local::versioned(Method::Minimal, move |page| {
        let revision = if page == 1 {
            origin.load(Ordering::Acquire)
        } else {
            0
        };
        let (status, body) = match revision {
            0 => pages(page),
            1 => (
                200,
                r#"{"items":[{"id":1,"quantity":11}],"next":[2]}"#.into(),
            ),
            2 => (429, "busy".into()),
            _ => (200, "not JSON".into()),
        };
        (status, body, Some(format!("\"{page}-{revision}\"")))
    })
    .unwrap();
    let mut cache = Cache::new(site, 4096);
    assert_eq!(cache.crawl(job(), 0, 2).unwrap().records[0].quantity, 5);
    assert!(cache.retained_bytes() > 0);
    version.store(1, Ordering::Release);
    let changed = cache.crawl(job(), 0, 2).unwrap();
    assert_eq!(changed.records[0].quantity, 11);
    assert_eq!(cache.origin().not_modified(), 2);
    assert_eq!(cache.crawl(job(), 0, 2).unwrap().records, changed.records);
    assert_eq!(cache.origin().requests(), 9);
    assert_eq!(cache.origin().not_modified(), 5);
    version.store(2, Ordering::Release);
    assert_eq!(
        cache.crawl(job(), 0, 2).unwrap_err().reason,
        Failure::Status(429)
    );
    assert_eq!(cache.retained_bytes(), 0);
    version.store(3, Ordering::Release);
    assert_eq!(
        cache.crawl(job(), 0, 2).unwrap_err().reason,
        Failure::Malformed
    );
    assert_eq!(cache.retained_bytes(), 0);
}

struct Script {
    expected: Vec<(Option<&'static str>, u16, Option<&'static str>)>,
}

impl Conditional for Script {
    fn request(&mut self, _: u32, _: Allowance, condition: Option<&str>) -> Result<Reply, Failure> {
        let (expected, status, tag) = self.expected.remove(0);
        assert_eq!(condition, expected);
        let body = if status == 304 {
            vec![]
        } else {
            pages(2).1.into_bytes()
        };
        Ok(Reply {
            response: Response { status, body },
            cacheable_etag: tag.map(str::to_owned),
        })
    }
}

#[test]
fn cache_scope_capacity_and_validator_fail_closed() {
    let old = Some("\"old\"");
    let other = Some("\"different\"");
    let mut cache = Cache::new(
        Script {
            expected: vec![
                (None, 304, old),
                (None, 200, old),
                (old, 304, other),
                (None, 200, Some("W/\"weak\"")),
                (None, 200, old),
                (old, 200, None),
                (None, 200, old),
                (None, 200, old),
                (old, 304, old),
            ],
        },
        4096,
    );
    assert_eq!(
        cache.crawl(job(), 2, 0).unwrap_err().reason,
        Failure::Status(304)
    );
    cache.crawl(job(), 2, 0).unwrap();
    assert_eq!(
        cache.crawl(job(), 2, 0).unwrap_err().reason,
        Failure::Status(304)
    );
    for _ in 0..4 {
        cache.crawl(job(), 2, 0).unwrap();
    }
    let mut different = job();
    different.source.id = "different".into();
    cache.crawl(different, 2, 0).unwrap();
    let mut small = job();
    small.source.id = "different".into();
    small.limits.max_bytes = 1;
    assert_eq!(
        cache.crawl(small, 2, 0).unwrap_err().reason,
        Failure::Limit(Resource::Bytes)
    );
    assert!(cache.origin().expected.is_empty());
    let mut tiny = Cache::new(
        Script {
            expected: vec![(None, 200, old); 2],
        },
        1,
    );
    for _ in 0..2 {
        tiny.crawl(job(), 2, 0).unwrap();
        assert_eq!(tiny.retained_bytes(), 0);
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
