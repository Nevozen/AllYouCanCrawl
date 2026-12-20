use std::io::{self, Write};

use aycc_core::SourceMode;
use aycc_sources::jeddah::{Day, Forecast, Predictability};
use chrono::{DateTime, SecondsFormat, Utc};
use serde::Serialize;

pub enum Format {
    Json,
    Csv,
}

#[derive(Serialize)]
struct Report<'a> {
    source: &'a str,
    source_mode: &'static str,
    location_id: u32,
    location: &'a str,
    time_zone: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    captured_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    model_updated_at: Option<String>,
    records: &'a [Day],
}

pub fn write(forecast: &Forecast, format: Format, mut out: impl Write) -> io::Result<()> {
    let provenance = &forecast.days.provenance;
    let report = Report {
        source: &provenance.source.id,
        source_mode: match provenance.source.mode {
            SourceMode::Fixture => "fixture",
            SourceMode::Imported => "imported",
            SourceMode::Live => "live",
        },
        location_id: forecast.location_id,
        location: &forecast.location,
        time_zone: &forecast.time_zone,
        captured_at: provenance
            .captured_at
            .map(|time| DateTime::<Utc>::from(time).to_rfc3339_opts(SecondsFormat::AutoSi, true)),
        model_updated_at: forecast
            .model_updated_at
            .map(|time| time.to_rfc3339_opts(SecondsFormat::AutoSi, true)),
        records: &forecast.days.records,
    };
    match format {
        Format::Json => {
            serde_json::to_writer_pretty(&mut out, &report)?;
            writeln!(out)
        }
        Format::Csv => report.write_csv(out),
    }
}

impl Report<'_> {
    fn write_csv(&self, out: impl Write) -> io::Result<()> {
        let mut writer = csv::Writer::from_writer(out);
        let percentages = self
            .records
            .iter()
            .any(|day| day.predictability_percent.is_some());
        let indicator = match self.records.first().map(|d| d.predictability) {
            Some(Predictability::Class(_)) => "predictability_class",
            _ => "predictability_icons",
        };
        let mut header = vec!["date", "high_c", "low_c", indicator];
        if percentages {
            header.push("predictability_percent");
        }
        header.extend([
            "source",
            "source_mode",
            "location_id",
            "location",
            "time_zone",
            "captured_at",
        ]);
        if self.model_updated_at.is_some() {
            header.push("model_updated_at");
        }
        writer.write_record(header)?;

        let id = self.location_id.to_string();
        for day in self.records {
            writer.write_field(day.date.to_string())?;
            writer.write_field(day.high_c.to_string())?;
            writer.write_field(day.low_c.to_string())?;
            let (Predictability::Icons(value) | Predictability::Class(value)) = day.predictability;
            writer.write_field(value.to_string())?;
            if percentages {
                writer.write_field(
                    day.predictability_percent
                        .map(|p| p.to_string())
                        .unwrap_or_default(),
                )?;
            }
            for value in [
                self.source,
                self.source_mode,
                &id,
                self.location,
                self.time_zone,
                self.captured_at.as_deref().unwrap_or_default(),
            ] {
                writer.write_field(value)?;
            }
            writer.write_record(self.model_updated_at.iter())?;
        }
        writer.flush()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aycc_sources::jeddah;

    #[test]
    fn live_outputs_classes_not_unverified_icons() {
        let mut forecast = jeddah::fixture().unwrap();
        forecast.days.provenance.source.mode = SourceMode::Live;
        forecast.model_updated_at = Some("2026-12-19T20:00:00Z".parse().unwrap());
        for day in &mut forecast.days.records {
            day.predictability = Predictability::Class(5);
        }
        let mut output = Vec::new();
        write(&forecast, Format::Json, &mut output).unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(report["source_mode"], "live");
        assert_eq!(report["records"][0]["predictability_class"], 5);
        assert!(report["records"][0].get("predictability_icons").is_none());
        output.clear();
        write(&forecast, Format::Csv, &mut output).unwrap();
        let mut csv = csv::Reader::from_reader(output.as_slice());
        assert_eq!(csv.headers().unwrap().get(3), Some("predictability_class"));
        assert_eq!(
            csv.records().next().unwrap().unwrap().iter().next_back(),
            Some("2026-12-19T20:00:00Z")
        );
    }

    #[test]
    fn escaping_and_partial_percentages_round_trip_in_both_formats() {
        let mut forecast = jeddah::fixture().unwrap();
        forecast.location = "Station, \"A\"".into();
        forecast.days.records[1].predictability_percent = Some(0.0);
        forecast.days.records[2].predictability_percent = Some(62.5);

        let mut output = Vec::new();
        write(&forecast, Format::Json, &mut output).unwrap();
        let report: serde_json::Value = serde_json::from_slice(&output).unwrap();
        assert_eq!(report["location"], forecast.location);
        assert!(report["records"][0].get("predictability_percent").is_none());
        assert_eq!(report["records"][1]["predictability_percent"], 0.0);
        assert_eq!(report["records"][2]["predictability_percent"], 62.5);

        output.clear();
        write(&forecast, Format::Csv, &mut output).unwrap();
        let mut csv = csv::Reader::from_reader(output.as_slice());
        assert_eq!(
            csv.headers().unwrap().get(4),
            Some("predictability_percent")
        );
        let mut rows = csv.records();
        for value in ["", "0", "62.5"] {
            let row = rows.next().unwrap().unwrap();
            assert_eq!(&row[4], value);
            assert_eq!(&row[8], forecast.location);
        }
    }
}
