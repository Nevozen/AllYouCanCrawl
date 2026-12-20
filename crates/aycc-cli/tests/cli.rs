use std::process::{Command, Output};

const ORACLE: &str = include_str!("../../../tests/fixtures/jeddah/expected.csv");

fn aycc(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_aycc"))
        .env_remove("METEOBLUE_API_KEY")
        .args(args)
        .output()
        .expect("run the workspace binary")
}

#[test]
fn help_describes_the_available_options() {
    for args in [&["--help"][..], &["-h"], &["forecast", "--help"]] {
        let output = aycc(args);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains("Usage: aycc"));
        assert!(help.contains("--help"));
        assert!(help.contains("--version"));
        assert!(help.contains("forecast --source fixture --format"));
    }
}

#[test]
fn version_matches_the_cli_package() {
    for flag in ["--version", "-V"] {
        let output = aycc(&[flag]);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        assert_eq!(
            output.stdout,
            concat!("aycc ", env!("CARGO_PKG_VERSION"), "\n").as_bytes()
        );
    }
}

#[test]
fn missing_unknown_and_extra_arguments_are_usage_errors() {
    for args in [&[][..], &["--unknown"], &["--help", "unexpected"]] {
        let output = aycc(args);
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("Usage: aycc")
        );
    }
}

fn repeatable_export(format: &str) -> Vec<u8> {
    let first = aycc(&["forecast", "--source", "fixture", "--format", format]);
    let second = aycc(&["forecast", "--format", format, "--source", "fixture"]);
    for run in [&first, &second] {
        assert!(run.status.success(), "{run:?}");
        assert!(run.stderr.is_empty());
        assert!(run.stdout.ends_with(b"\n"));
    }
    assert_eq!(first.stdout, second.stdout);
    first.stdout
}

#[test]
fn json_identifies_the_fixture_and_reproduces_the_oracle() {
    let report: serde_json::Value = serde_json::from_slice(&repeatable_export("json")).unwrap();
    assert_eq!(report["source"], "meteoblue");
    assert_eq!(report["source_mode"], "fixture");
    assert_eq!(report["location_id"], 6300018);
    assert_eq!(
        report["location"],
        "Jeddah King Abdul Aziz International Airport"
    );
    assert_eq!(report["time_zone"], "Asia/Riyadh");
    assert_eq!(report["captured_at"], "2026-12-19T21:00:00Z");
    let mut expected = ORACLE.lines().skip(1);
    for day in report["records"].as_array().unwrap() {
        let row = format!(
            "{},{},{},{}",
            day["date"].as_str().unwrap(),
            day["high_c"].as_f64().unwrap(),
            day["low_c"].as_f64().unwrap(),
            day["predictability_icons"].as_u64().unwrap(),
        );
        assert_eq!(expected.next(), Some(row.as_str()));
        assert!(day.get("predictability_percent").is_none());
    }
    assert_eq!(expected.next(), None);
}

#[test]
fn csv_adds_provenance_to_every_oracle_row() {
    let csv = repeatable_export("csv");
    let mut reader = csv::Reader::from_reader(csv.as_slice());
    let mut expected = ORACLE.lines();
    let header = format!(
        "{},source,source_mode,location_id,location,time_zone,captured_at",
        expected.next().unwrap()
    );
    assert_eq!(
        reader
            .headers()
            .unwrap()
            .iter()
            .collect::<Vec<_>>()
            .join(","),
        header
    );
    for row in reader.records() {
        let row = row.unwrap();
        let values = row.iter().take(4).collect::<Vec<_>>().join(",");
        assert_eq!(expected.next(), Some(values.as_str()));
        assert_eq!(
            row.iter().skip(4).collect::<Vec<_>>(),
            [
                "meteoblue",
                "fixture",
                "6300018",
                "Jeddah King Abdul Aziz International Airport",
                "Asia/Riyadh",
                "2026-12-19T21:00:00Z",
            ]
        );
    }
    assert_eq!(expected.next(), None);
}

#[test]
fn forecast_requires_an_explicit_supported_source_and_format_without_fallback() {
    for args in [
        &["forecast", "--format", "json"][..],
        &["forecast", "--source", "fixture"],
        &["forecast", "--source", "imported", "--format", "json"],
        &["forecast", "--source", "fixture", "--format", "xml"],
        &[
            "forecast", "--source", "fixture", "--format", "json", "--source", "live",
        ],
    ] {
        let output = aycc(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("Usage: aycc forecast")
        );
    }
}

#[test]
fn live_without_authorization_fails_before_a_request_and_never_replays() {
    for format in ["json", "csv"] {
        let output = aycc(&["forecast", "--source", "live", "--format", format]);
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert!(
            String::from_utf8(output.stderr)
                .unwrap()
                .contains("METEOBLUE_API_KEY")
        );
    }
}
