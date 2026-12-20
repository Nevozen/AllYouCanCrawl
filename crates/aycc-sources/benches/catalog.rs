//! One measured trial per process. The parent reads CPU and high-water RSS
//! before allowing teardown. No persistent files or child processes.

use std::env;
use std::io::{self, Write};
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use aycc_core::{Job, Limits, Source, SourceMode};
use aycc_engine::crawl;
use aycc_sources::catalog::Catalog;
use aycc_store::Cache;
use serde_json::json;
use support::{Local, Method};

#[path = "../tests/support/mod.rs"]
mod support;

enum Driver {
    Full(Local),
    Conditional(Cache<Local>),
}

impl Driver {
    fn server(&self) -> &Local {
        match self {
            Self::Full(server) => server,
            Self::Conditional(cache) => cache.origin(),
        }
    }
}

fn site(method: &str, pages: u32, changes: Arc<AtomicU32>) -> Driver {
    let page = move |id: u32| {
        let version = u32::from(id % 100 < changes.load(Ordering::Acquire));
        let quantity = (7 * id + 3) % 101 + version;
        let next = if id + 1 < pages {
            (id + 1).to_string()
        } else {
            String::new()
        };
        (
            format!(r#"{{"items":[{{"id":{id},"quantity":{quantity}}}],"next":[{next}]}}"#),
            version,
        )
    };
    match method {
        "minimal" | "spider" => {
            let adapter = if method == "minimal" {
                Method::Minimal
            } else {
                Method::Spider
            };
            Driver::Full(Local::new(adapter, move |id| (200, page(id).0)).expect("local server"))
        }
        "full" | "conditional" => {
            let server = Local::versioned(Method::Minimal, move |id| {
                let (body, version) = page(id);
                (200, body, Some(format!("\"{id}-{version}\"")))
            })
            .expect("local server");
            if method == "full" {
                Driver::Full(server)
            } else {
                Driver::Conditional(Cache::new(server, 2 * 1024 * 1024))
            }
        }
        _ => panic!("unknown method"),
    }
}

fn trial(driver: &mut Driver, pages: u32, changes: u32) -> serde_json::Value {
    let server = driver.server();
    let requests_before = server.requests();
    let payload_before = server.payload();
    let unchanged_before = server.not_modified();
    let (sent_before, received_before) = server.traffic();
    let job = Job {
        source: Source {
            id: "loopback-catalog".into(),
            mode: SourceMode::Fixture,
        },
        schema: Catalog,
        limits: Limits {
            max_requests: u64::from(pages),
            max_bytes: 16 * 1024 * 1024,
            max_concurrency: 1,
            max_duration: Duration::from_secs(120),
        },
    };
    let result = match driver {
        Driver::Full(server) => crawl(job, server, 0, pages - 1),
        Driver::Conditional(cache) => cache.crawl(job, 0, pages - 1),
    }
    .expect("complete bounded traversal");
    let server = driver.server();
    let requests = server.requests() - requests_before;
    assert_eq!(requests, u64::from(pages));
    assert_eq!(requests, result.usage.requests);
    assert_eq!(result.records.len(), pages as usize);
    for (expected_id, item) in (0..pages).zip(&result.records) {
        assert_eq!(item.id, expected_id);
        let updated = u32::from(expected_id % 100 < changes);
        assert_eq!(item.quantity, (expected_id * 7 + 3) % 101 + updated);
    }
    let (sent, received) = server.traffic();
    json!({
        "requests": requests, "records": result.records.len(), "errors": 0,
        "sent_bytes": sent - sent_before, "received_bytes": received - received_before,
        "body_bytes": server.payload() - payload_before, "persisted_bytes": 0,
        "decoded_bytes": result.usage.bytes,
        "not_modified": server.not_modified() - unchanged_before,
        "retained_bytes": match driver {
            Driver::Conditional(cache) => cache.retained_bytes(),
            Driver::Full(_) => 0,
        },
    })
}

fn signal() -> String {
    let mut line = String::new();
    assert!(io::stdin().read_line(&mut line).expect("benchmark input") > 0);
    line.trim().to_owned()
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let changes = Arc::new(AtomicU32::new(0));
    if args.first().is_none_or(|s| s != "--measure") {
        for method in ["minimal", "spider", "full", "conditional"] {
            trial(&mut site(method, 8, changes.clone()), 8, 0);
        }
        return;
    }
    let method = &args[1];
    let pages = args[3].parse().expect("page count");
    assert!((1..=10_000).contains(&pages));
    assert_eq!(signal(), "start");
    let rate = match args[2].as_str() {
        "cold" | "warm" => 0,
        phase => phase
            .strip_prefix("refresh-")
            .expect("phase")
            .parse()
            .expect("update rate"),
    };
    assert!(rate <= 100);
    let mut server = (args[2] != "cold").then(|| {
        let mut server = site(method, pages, changes.clone());
        trial(&mut server, pages, 0);
        server
    });
    changes.store(rate, Ordering::Release);
    println!("ready");
    io::stdout().flush().unwrap();
    assert_eq!(signal(), "go");
    let started = Instant::now();
    let local = server.get_or_insert_with(|| site(method, pages, changes));
    let setup = started.elapsed();
    let mut metrics = trial(local, pages, rate);
    metrics["elapsed_s"] = json!(started.elapsed().as_secs_f64());
    metrics["setup_s"] = json!(setup.as_secs_f64());
    println!("{metrics}");
    io::stdout().flush().unwrap();
    assert_eq!(signal(), "done");
}
