use aycc_core::{Error as CoreError, FieldError, Resource, SourceMode};
use aycc_sources::jeddah::{Error, Forecast, Predictability, fixture, parse_fixture};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};

const INPUT: &[u8] = include_bytes!("../../../tests/fixtures/jeddah/basic-day.json");
const ORACLE: &str = include_str!("../../../tests/fixtures/jeddah/expected.csv");
const CLOCK: &str = "2026-12-20T00:15:00+03:00";

fn sample() -> Value {
    serde_json::from_slice(INPUT).unwrap()
}

fn replay(input: &Value, clock: &str) -> Result<Forecast, Error> {
    parse_fixture(&serde_json::to_vec(input).unwrap(), clock)
}

#[test]
fn all_seven_dates_and_twenty_one_values_match_the_independent_oracle() {
    let forecast = fixture().unwrap();
    assert_eq!(forecast.location_id, 6300018);
    assert_eq!(
        forecast.location,
        "Jeddah King Abdul Aziz International Airport"
    );
    assert_eq!(forecast.time_zone, "Asia/Riyadh");
    let batch = forecast.days;
    assert_eq!(batch.provenance.source.id, "meteoblue");
    assert_eq!(batch.provenance.source.mode, SourceMode::Fixture);
    let captured = DateTime::<Utc>::from(batch.provenance.captured_at.unwrap());
    assert_eq!(captured.to_rfc3339(), "2026-12-19T21:00:00+00:00");
    assert_eq!(batch.usage.requests, 0);
    assert_eq!(batch.usage.bytes, INPUT.len() as u64);
    assert_eq!(batch.records.len(), 7);
    let mut expected = ORACLE.lines().skip(1);
    for day in batch.records {
        let Predictability::Icons(icons) = day.predictability else {
            panic!("expected icons")
        };
        let row = format!("{},{},{},{}", day.date, day.high_c, day.low_c, icons);
        assert_eq!(expected.next(), Some(row.as_str()));
        assert_eq!(day.predictability_percent, None);
    }
    assert_eq!(expected.next(), None);
}

#[test]
fn changed_values_survive_and_zero_icons_do_not_imply_a_percentage() {
    let mut input = sample();
    let data = &mut input["data_day"];
    data["temperature_max"][0] = json!(31.375);
    data["temperature_min"][1] = json!(24.75);
    data["predictability_class"] = json!([1, 2, 3, 4, 5, 5, 4]);
    data["predictability_percent"] = json!([null, 0, 52.5, 100, null, null, null]);
    let days = replay(&input, CLOCK).unwrap().days.records;
    assert_eq!(days[0].high_c, 31.375);
    assert_eq!(days[1].low_c, 24.75);
    let icons: Vec<_> = days.iter().map(|day| day.predictability).collect();
    assert_eq!(icons, [0, 1, 2, 3, 4, 4, 3].map(Predictability::Icons));
    assert_eq!(days[0].predictability_percent, None);
    assert_eq!(days[1].predictability_percent, Some(0.0));
    assert_eq!(days[2].predictability_percent, Some(52.5));
    assert_eq!(days[3].predictability_percent, Some(100.0));
}

#[test]
fn freshness_changes_at_riyadh_midnight_not_utc_midnight() {
    assert!(parse_fixture(INPUT, "2026-12-19T21:00:00Z").is_ok());
    assert!(parse_fixture(INPUT, "2026-12-20T20:59:59Z").is_ok());
    assert!(matches!(
        parse_fixture(INPUT, "2026-12-20T21:00:00Z"),
        Err(Error::Stale(_))
    ));
    assert!(matches!(
        parse_fixture(INPUT, "2026-12-19T20:59:59Z"),
        Err(Error::InvalidMetadata {
            field: "captured_at",
            ..
        })
    ));
    assert!(parse_fixture(INPUT, "invalid").is_err());
    let mut input = sample();
    input["metadata"]["captured_at"] = json!("2026-12-19T23:59:59+03:00");
    assert!(matches!(replay(&input, CLOCK), Err(Error::Stale(_))));
}

#[test]
fn consecutive_local_days_cross_leap_day_and_year_end() {
    for dates in [
        [
            "2024-02-27",
            "2024-02-28",
            "2024-02-29",
            "2024-03-01",
            "2024-03-02",
            "2024-03-03",
            "2024-03-04",
        ],
        [
            "2026-12-29",
            "2026-12-30",
            "2026-12-31",
            "2027-01-01",
            "2027-01-02",
            "2027-01-03",
            "2027-01-04",
        ],
    ] {
        let mut input = sample();
        let clock = format!("{}T00:00:00+03:00", dates[0]);
        input["metadata"]["captured_at"] = json!(clock);
        input["data_day"]["time"] = json!(dates);
        let days = replay(&input, &clock).unwrap().days.records;
        assert_eq!(days[6].date.to_string(), dates[6]);
    }
}

#[test]
fn wrong_station_zone_offset_units_and_malformed_metadata_are_rejected() {
    for (path, value) in [
        ("/metadata/location_id", json!(1)),
        ("/metadata/name", json!("Another station")),
        ("/metadata/timezone", json!("UTC")),
        ("/metadata/captured_at", json!("2026-12-20T00:00:00+04:00")),
        ("/metadata/captured_at", json!("not a timestamp")),
        ("/units/temperature", json!("F")),
    ] {
        let mut input = sample();
        *input.pointer_mut(path).unwrap() = value;
        assert!(
            matches!(replay(&input, CLOCK), Err(Error::InvalidMetadata { .. })),
            "{path}"
        );
    }
}

#[test]
fn missing_data_invalid_indicators_bad_dates_and_inverted_temperatures_fail() {
    for (path, value) in [
        ("/data_day/time/0", json!("2026-12-19")),
        ("/data_day/time/1", json!("2026-12-20")),
        ("/data_day/time/3", json!("2026-12-24")),
        ("/data_day/time/6", json!("2026-12-32")),
        ("/data_day/temperature_max/0", json!(null)),
        ("/data_day/temperature_min/0", json!(32)),
        ("/data_day/predictability_class/0", json!(0)),
        ("/data_day/predictability_class/0", json!(6)),
        ("/data_day/predictability_class/0", json!(2.5)),
    ] {
        let mut input = sample();
        *input.pointer_mut(path).unwrap() = value;
        assert!(replay(&input, CLOCK).is_err(), "{path}");
    }
    let mut input = sample();
    input["data_day"]["predictability_class"][3] = Value::Null;
    assert!(matches!(
        replay(&input, CLOCK),
        Err(Error::Validation(CoreError::InvalidRecord {
            row: 4,
            reason: FieldError::Missing("predictability_class"),
            ..
        }))
    ));
    for percent in [json!(-1), json!(101)] {
        let mut input = sample();
        input["data_day"]["predictability_percent"] = json!([percent, 0, 0, 0, 0, 0, 0]);
        assert!(replay(&input, CLOCK).is_err());
    }
}

#[test]
fn rejects_malformed_unaligned_and_oversized_input_without_echoing_payloads() {
    let error = parse_fixture(b"not-json", CLOCK).unwrap_err();
    assert!(!error.to_string().contains("not-json"));
    for (field, value) in [
        ("time", json!([])),
        ("temperature_max", json!([1, 2, 3, 4, 5, 6])),
        ("temperature_min", json!([1, 2, 3, 4, 5, 6, 7, 8])),
        ("predictability_class", json!(null)),
        ("predictability_percent", json!([50])),
    ] {
        let mut input = sample();
        input["data_day"][field] = value;
        assert!(
            matches!(replay(&input, CLOCK), Err(Error::Malformed(_))),
            "{field}"
        );
    }
    let error = parse_fixture(&vec![b' '; 16 * 1024 + 1], CLOCK).unwrap_err();
    assert!(matches!(
        error,
        Error::Validation(CoreError::LimitExceeded {
            resource: Resource::Bytes,
            ..
        })
    ));
}
