//! One measured trial per process. The parent reads CPU and high-water RSS
//! before allowing teardown. No persistent files or child processes.

use std::env;
use std::io::{self, Write};
use std::time::{Duration, Instant};

use aycc_core::{Job, Limits, Source, SourceMode};
use aycc_engine::crawl;
use aycc_sources::catalog::Catalog;
use serde_json::json;
use support::{Local, Method};

#[path = "../tests/support/mod.rs"]
mod support;

fn site(method: Method, pages: u32) -> Local {
    Local::new(method, move |id| {
        let quantity = (7 * id + 3) % 101;
        let next = if id + 1 < pages {
            (id + 1).to_string()
        } else {
            String::new()
        };
        (
            200,
            format!(r#"{{"items":[{{"id":{id},"quantity":{quantity}}}],"next":[{next}]}}"#),
        )
    })
    .expect("local server")
}

fn trial(server: &mut Local, pages: u32) -> serde_json::Value {
    let requests_before = server.requests();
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
    let result = crawl(job, server, 0, pages - 1).expect("complete bounded traversal");
    let requests = server.requests() - requests_before;
    assert_eq!(requests, u64::from(pages));
    assert_eq!(requests, result.usage.requests);
    assert_eq!(result.records.len(), pages as usize);
    for (expected_id, item) in (0..pages).zip(&result.records) {
        assert_eq!(item.id, expected_id);
        assert_eq!(item.quantity, (expected_id * 7 + 3) % 101);
    }
    let (sent, received) = server.traffic();
    json!({
        "requests": requests, "records": result.records.len(), "errors": 0,
        "sent_bytes": sent - sent_before, "received_bytes": received - received_before,
        "body_bytes": result.usage.bytes, "persisted_bytes": 0,
    })
}

fn signal() -> String {
    let mut line = String::new();
    assert!(io::stdin().read_line(&mut line).expect("benchmark input") > 0);
    line.trim().to_owned()
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_none_or(|s| s != "--measure") {
        for method in [Method::Minimal, Method::Spider] {
            trial(&mut site(method, 8), 8);
        }
        return;
    }
    let method = match args[1].as_str() {
        "minimal" => Method::Minimal,
        "spider" => Method::Spider,
        _ => panic!("unknown method"),
    };
    let pages = args[3].parse().expect("page count");
    assert!((1..=10_000).contains(&pages));
    assert_eq!(signal(), "start");
    let mut server = match args[2].as_str() {
        "cold" => None,
        "warm" => {
            let mut server = site(method, pages);
            trial(&mut server, pages);
            Some(server)
        }
        _ => panic!("unknown phase"),
    };
    println!("ready");
    io::stdout().flush().unwrap();
    assert_eq!(signal(), "go");
    let started = Instant::now();
    let local = server.get_or_insert_with(|| site(method, pages));
    let setup = started.elapsed();
    let mut metrics = trial(local, pages);
    metrics["elapsed_s"] = json!(started.elapsed().as_secs_f64());
    metrics["setup_s"] = json!(setup.as_secs_f64());
    println!("{metrics}");
    io::stdout().flush().unwrap();
    assert_eq!(signal(), "done");
}
