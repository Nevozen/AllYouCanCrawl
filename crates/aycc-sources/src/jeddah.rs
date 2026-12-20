//! Offline, synthetic basic-day replay. No live provider mapping is implied.

use std::fmt;
use std::time::{Duration, SystemTime};

use aycc_core::{Batch, FieldError, Job, Limits, Schema, Source, SourceMode, Usage, required};
use chrono::{DateTime, Days, NaiveDate};
use serde::{Deserialize, Serialize};

const DAYS: usize = 7;
const FIXTURE: &[u8] = include_bytes!("../../../tests/fixtures/jeddah/basic-day.json");
const REPLAY_AT: &str = "2026-12-19T21:15:00Z";
const OFFLINE: Limits = Limits {
    max_requests: 0,
    max_bytes: 16 * 1024,
    max_concurrency: 0,
    max_duration: Duration::ZERO,
};

#[derive(Debug, PartialEq)]
pub struct Forecast {
    pub location_id: u32,
    pub location: String,
    pub time_zone: String,
    pub days: Batch<Day>,
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Day {
    pub date: NaiveDate,
    pub high_c: f64,
    pub low_c: f64,
    pub predictability_icons: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predictability_percent: Option<f64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    Malformed(Usage),
    InvalidMetadata { field: &'static str, usage: Usage },
    Stale(Usage),
    Validation(aycc_core::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(_) => {
                f.write_str("expected a basic-day fixture with seven aligned days")
            }
            Self::InvalidMetadata { field, .. } => write!(f, "invalid fixture metadata: {field}"),
            Self::Stale(_) => f.write_str("fixture was captured before the local replay date"),
            Self::Validation(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for Error {}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixture {
    metadata: Metadata,
    units: Units,
    data_day: Columns,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Metadata {
    location_id: u32,
    name: String,
    timezone: String,
    captured_at: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Units {
    temperature: String,
}

// Fixed-size columns reject short and long arrays before indexing any row.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Columns {
    time: [String; DAYS],
    temperature_max: [Option<f64>; DAYS],
    temperature_min: [Option<f64>; DAYS],
    predictability_class: [Option<u8>; DAYS],
    predictability_percent: Option<[Option<f64>; DAYS]>,
}

struct DailySchema {
    start: NaiveDate,
    columns: Columns,
}

impl Schema for DailySchema {
    type Input = usize;
    type Record = Day;

    fn validate(&self, index: usize) -> Result<Day, FieldError> {
        let data = &self.columns;
        let date = self
            .start
            .checked_add_days(Days::new(index as u64))
            .ok_or(FieldError::Invalid("time"))?;
        if data.time[index] != date.to_string() {
            return Err(FieldError::Invalid("time"));
        }
        let high_c = required("temperature_max", data.temperature_max[index])?;
        let low_c = required("temperature_min", data.temperature_min[index])?;
        if !high_c.is_finite() || !low_c.is_finite() || high_c < low_c {
            return Err(FieldError::Invalid("temperature_max/temperature_min"));
        }
        let class = required("predictability_class", data.predictability_class[index])?;
        if !(1..=5).contains(&class) {
            return Err(FieldError::Invalid("predictability_class"));
        }
        let percent = data.predictability_percent.as_ref().and_then(|p| p[index]);
        if percent.is_some_and(|p| !(0.0..=100.0).contains(&p)) {
            return Err(FieldError::Invalid("predictability_percent"));
        }
        Ok(Day {
            date,
            high_c,
            low_c,
            // Only the synthetic fixture defines this 1..=5 to 0..=4 mapping.
            predictability_icons: class - 1,
            predictability_percent: percent,
        })
    }
}

/// Replay the bundled example at its fixed reference instant.
pub fn fixture() -> Result<Forecast, Error> {
    parse_fixture(FIXTURE, REPLAY_AT)
}

/// Validate a synthetic snapshot against an independent RFC 3339 clock.
pub fn parse_fixture(input: &[u8], as_of: &str) -> Result<Forecast, Error> {
    let usage = Usage {
        bytes: input.len() as u64,
        ..Usage::default()
    };
    OFFLINE.check(usage).map_err(Error::Validation)?;
    let sample: Fixture = serde_json::from_slice(input).map_err(|_| Error::Malformed(usage))?;
    let meta = sample.metadata;
    let invalid = |field| Error::InvalidMetadata { field, usage };
    if meta.location_id != 6300018 || meta.name != "Jeddah King Abdul Aziz International Airport" {
        return Err(invalid("location"));
    }
    if meta.timezone != "Asia/Riyadh" {
        return Err(invalid("timezone"));
    }
    if sample.units.temperature != "C" {
        return Err(invalid("units.temperature"));
    }

    let now = DateTime::parse_from_rfc3339(as_of).map_err(|_| invalid("as_of"))?;
    let captured =
        DateTime::parse_from_rfc3339(&meta.captured_at).map_err(|_| invalid("captured_at"))?;
    if captured.offset().local_minus_utc() != 3 * 3600 || captured > now {
        return Err(invalid("captured_at"));
    }
    let start = now.with_timezone(captured.offset()).date_naive();
    if captured.date_naive() != start {
        return Err(Error::Stale(usage));
    }
    let seconds = u64::try_from(captured.timestamp()).map_err(|_| invalid("captured_at"))?;
    let captured_at = SystemTime::UNIX_EPOCH
        .checked_add(Duration::new(seconds, captured.timestamp_subsec_nanos()))
        .ok_or_else(|| invalid("captured_at"))?;

    let job = Job {
        source: Source {
            id: "meteoblue".into(),
            mode: SourceMode::Fixture,
        },
        schema: DailySchema {
            start,
            columns: sample.data_day,
        },
        limits: OFFLINE,
    };
    let days = job
        .validate(0..DAYS, Some(captured_at), usage)
        .map_err(Error::Validation)?;
    Ok(Forecast {
        location_id: meta.location_id,
        location: meta.name,
        time_zone: meta.timezone,
        days,
    })
}
