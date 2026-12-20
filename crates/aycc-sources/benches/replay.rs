//! CPU-only workload. Validate each replay against the historical CSV, not
//! against an earlier invocation of the same adapter.

use std::env;
use std::hint::black_box;
use std::time::SystemTime;

use aycc_core::SourceMode;
use aycc_sources::jeddah::{Day, Predictability, fixture};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

mod worker;

const ORACLE: &str = include_str!("../../../tests/fixtures/jeddah/expected.csv");

fn expected() -> Vec<Day> {
    ORACLE
        .lines()
        .skip(1)
        .map(|line| {
            let mut fields = line.split(',');
            Day {
                date: fields.next().unwrap().parse().unwrap(),
                high_c: fields.next().unwrap().parse().unwrap(),
                low_c: fields.next().unwrap().parse().unwrap(),
                predictability: Predictability::Icons(fields.next().unwrap().parse().unwrap()),
                predictability_percent: None,
            }
        })
        .collect()
}

fn trial(replays: u64, days: &[Day], captured: SystemTime) -> Value {
    let mut decoded = 0;
    for _ in 0..replays {
        let forecast = black_box(fixture().expect("complete fixture"));
        assert_eq!(forecast.location_id, 6300018);
        assert_eq!(
            forecast.location,
            "Jeddah King Abdul Aziz International Airport"
        );
        assert_eq!(forecast.time_zone, "Asia/Riyadh");
        let batch = forecast.days;
        assert_eq!(batch.provenance.source.id, "meteoblue");
        assert_eq!(batch.provenance.source.mode, SourceMode::Fixture);
        assert_eq!(batch.provenance.captured_at, Some(captured));
        assert_eq!(batch.records, days);
        assert_eq!(batch.usage.requests, 0);
        decoded += batch.usage.bytes;
    }
    json!({
        "records": replays * days.len() as u64, "requests": 0, "errors": 0,
        "decoded_bytes": decoded, "body_bytes": 0, "not_modified": 0,
        "sent_bytes": 0, "received_bytes": 0, "persisted_bytes": 0,
        "retained_bytes": 0, "setup_s": 0.0,
    })
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let days = expected();
    assert_eq!(days.len(), 7);
    let captured = "2026-12-19T21:00:00Z"
        .parse::<DateTime<Utc>>()
        .unwrap()
        .into();
    if args.first().is_none_or(|s| s != "--measure") {
        trial(1, &days, captured);
        return;
    }
    let count = args[3].parse().expect("replay count");
    worker::wait("start");
    trial(1, &days, captured);
    worker::measure(|| trial(count, &days, captured));
}
