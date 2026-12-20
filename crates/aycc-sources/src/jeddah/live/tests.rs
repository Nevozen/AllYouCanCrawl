use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::thread;

use serde_json::{Value, json};

use super::*;
use crate::jeddah::Predictability;

fn clock() -> SystemTime {
    "2026-12-19T21:15:00Z"
        .parse::<DateTime<Utc>>()
        .unwrap()
        .into()
}

fn package() -> Value {
    json!({
        "metadata": {"latitude": 21.67, "longitude": 39.15, "height": 14, "utc_timeoffset": 3,
                     "modelrun_updatetime_utc": "2026-12-19 20:20"},
        "units": {"temperature": "C", "predictability": "percent"},
        "data_day": {
            "time": ["2026-12-20", "2026-12-21", "2026-12-22", "2026-12-23",
                     "2026-12-24", "2026-12-25", "2026-12-26"],
            "temperature_max": [30.125, 32, 32, 34, 31, 31, 33],
            "temperature_min": [22, 23, 19, 24, 24, 23, 22],
            "predictability_class": [0, 1, 2, 3, 4, 5, 5],
            "predictability": [0, 25, 50, 75.5, null, 89, 91],
            "pictocode": [1, 1, 1, 1, 1, 1, 1]
        }
    })
}

fn mock(status: u16, body: String, slow: bool) -> Result<Forecast, Error> {
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/packages/basic-day", server.local_addr().unwrap());
    let worker = thread::spawn(move || {
        let (mut socket, _) = server.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(2)))
            .unwrap();
        let mut lines = BufReader::new(&socket).lines();
        let request = lines.next().unwrap().unwrap();
        assert!(request.starts_with("GET /packages/basic-day?"));
        assert!(request.contains("forecastDays=7") && request.contains("apikey=mock-only"));
        for line in lines {
            if line.unwrap().is_empty() {
                break;
            }
        }
        if slow {
            thread::sleep(Duration::from_millis(600));
        }
        let _ = write!(
            socket,
            "HTTP/1.1 {status} Test\r\nContent-Length: {}\r\nLocation: /private\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
    });
    let timeout = if slow {
        Duration::from_millis(200)
    } else {
        Duration::from_secs(3)
    };
    let result = fetch(
        &Agent::new_with_config(config(timeout)),
        &url,
        "mock-only",
        clock,
    );
    worker.join().unwrap();
    result
}

#[test]
fn live_uses_current_local_dates_and_preserves_provider_values() {
    let input = package().to_string();
    let forecast = mock(200, input.clone(), false).unwrap();
    assert_eq!(forecast.days.usage.bytes, input.len() as u64);
    assert_eq!(forecast.days.usage.requests, 1);
    assert_eq!(forecast.days.provenance.source.mode, SourceMode::Live);
    assert_eq!(forecast.days.provenance.captured_at, Some(clock()));
    assert_eq!(
        forecast.model_updated_at.unwrap().to_rfc3339(),
        "2026-12-19T20:20:00+00:00"
    );
    let days = forecast.days.records;
    assert_eq!(days.len(), 7);
    assert_eq!(days[0].high_c, 30.125);
    assert_eq!(days[0].predictability, Predictability::Class(0));
    assert_eq!(days[6].predictability, Predictability::Class(5));
    assert_eq!(days[3].predictability_percent, Some(75.5));
    assert_eq!(days[4].predictability_percent, None);
}

#[test]
fn rejects_wrong_station_units_local_day_and_model_freshness() {
    for (path, value) in [
        ("/metadata/longitude", json!(39.10)),
        ("/metadata/utc_timeoffset", json!(0)),
        (
            "/metadata/modelrun_updatetime_utc",
            json!("2026-12-18 21:14"),
        ),
        (
            "/metadata/modelrun_updatetime_utc",
            json!("2026-12-19T22:00:00Z"),
        ),
        ("/units/temperature", json!("F")),
        ("/units/predictability", json!("fraction")),
        ("/data_day/time/0", json!("2026-12-19")),
        ("/data_day/predictability_class/1", json!(1.5)),
        ("/data_day/predictability_class/1", json!(6)),
        ("/data_day/temperature_min", json!([17])),
    ] {
        let mut input = package();
        *input.pointer_mut(path).unwrap() = value;
        assert!(
            decode(
                &serde_json::to_vec(&input).unwrap(),
                clock(),
                Usage::default()
            )
            .is_err(),
            "{path}"
        );
    }
}

#[test]
fn failures_never_disclose_key_url_headers_or_body() {
    for status in [200, 302, 401, 429, 500] {
        let error = mock(status, "body-marker".into(), false).unwrap_err();
        if status != 200 {
            assert!(matches!(error, Error::Status(code, _) if code == status));
        }
        let diagnostic = format!("{error} {error:?}");
        for text in ["body-marker", "mock-only", "apikey", "/private", "http:"] {
            assert!(!diagnostic.contains(text));
        }
    }
    assert!(matches!(
        mock(200, " ".repeat(256 * 1024 + 1), false),
        Err(Error::Validation(aycc_core::Error::LimitExceeded {
            resource: aycc_core::Resource::Bytes,
            ..
        }))
    ));
    assert!(matches!(
        mock(200, String::new(), true),
        Err(Error::Timeout(_))
    ));
}

#[test]
fn live_dns_excludes_local_and_special_networks() {
    for value in [
        "127.0.0.1",
        "169.254.169.254",
        "192.168.2.1",
        "172.16.0.1",
        "10.1.1.1",
        "100.64.1.2",
        "0.0.0.0",
        "::1",
        "fc00::1",
        "::ffff:127.0.0.1",
    ] {
        assert!(!public_address(value.parse().unwrap()));
    }
    assert!(public_address("1.1.1.1".parse().unwrap()));
}
