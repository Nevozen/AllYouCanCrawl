//! Jeddah daily forecasts. Keep the synthetic replay and live input distinct.

use std::fmt;
use std::time::{Duration, SystemTime};

use aycc_core::{Batch, FieldError, Job, Limits, Schema, Source, SourceMode, Usage, required};
use chrono::{DateTime, Days, NaiveDate};
use serde::{Deserialize, Serialize};

mod live;
pub use live::live;

const STATION: &str = "Jeddah King Abdul Aziz International Airport";
const STATION_ID: u32 = 6300018;
const ZONE: &str = "Asia/Riyadh";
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
    pub model_updated_at: Option<DateTime<chrono::Utc>>,
    pub days: Batch<Day>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub enum Predictability {
    #[serde(rename = "predictability_icons")]
    Icons(u8),
    #[serde(rename = "predictability_class")]
    Class(u8),
}

#[derive(Debug, PartialEq, Serialize)]
pub struct Day {
    pub date: NaiveDate,
    pub high_c: f64,
    pub low_c: f64,
    #[serde(flatten)]
    pub predictability: Predictability,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub predictability_percent: Option<f64>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    MissingKey,
    Timeout(Usage),
    Transport(Usage),
    Status(u16, Usage),
    Malformed(Usage),
    InvalidMetadata { field: &'static str, usage: Usage },
    Stale(Usage),
    Validation(aycc_core::Error),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingKey => f.write_str("live mode requires METEOBLUE_API_KEY"),
            Self::Timeout(_) => f.write_str("forecast request timed out"),
            Self::Transport(_) => f.write_str("forecast request failed"),
            Self::Status(status, _) => write!(f, "forecast request returned HTTP {status}"),
            Self::Malformed(_) => f.write_str("expected seven aligned basic-day records"),
            Self::InvalidMetadata { field, .. } => write!(f, "invalid forecast metadata: {field}"),
            Self::Stale(_) => f.write_str("stale forecast"),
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
    predictability_class: [Option<f64>; DAYS],
    predictability_percent: Option<[Option<f64>; DAYS]>,
}

struct DailySchema {
    start: NaiveDate,
    columns: Columns,
    mode: SourceMode,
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
        if !(0.0..=5.0).contains(&class) || class.fract() != 0.0 {
            return Err(FieldError::Invalid("predictability_class"));
        }
        let class = class as u8;
        let predictability = match self.mode {
            SourceMode::Fixture => Predictability::Icons(
                class
                    .checked_sub(1)
                    .ok_or(FieldError::Invalid("predictability_class"))?,
            ),
            _ => Predictability::Class(class),
        };
        let percent = data.predictability_percent.as_ref().and_then(|p| p[index]);
        if percent.is_some_and(|p| !(0.0..=100.0).contains(&p)) {
            return Err(FieldError::Invalid("predictability_percent"));
        }
        Ok(Day {
            date,
            high_c,
            low_c,
            predictability,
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
    if meta.location_id != STATION_ID || meta.name != STATION {
        return Err(invalid("location"));
    }
    if meta.timezone != ZONE {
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

    let schema = DailySchema {
        start,
        columns: sample.data_day,
        mode: SourceMode::Fixture,
    };
    validate(schema, captured_at, None, OFFLINE, usage)
}

fn validate(
    schema: DailySchema,
    captured_at: SystemTime,
    model_updated_at: Option<DateTime<chrono::Utc>>,
    limits: Limits,
    usage: Usage,
) -> Result<Forecast, Error> {
    let job = Job {
        source: Source {
            id: "meteoblue".into(),
            mode: schema.mode,
        },
        schema,
        limits,
    };
    let days = job
        .validate(0..DAYS, Some(captured_at), usage)
        .map_err(Error::Validation)?;
    Ok(Forecast {
        location_id: STATION_ID,
        location: STATION.into(),
        time_zone: ZONE.into(),
        model_updated_at,
        days,
    })
}
