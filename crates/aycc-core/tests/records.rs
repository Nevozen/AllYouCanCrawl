use std::time::{Duration, SystemTime};

use aycc_core::{
    Error, FieldError, Job, Limits, Resource, Schema, Source, SourceMode, Usage, required,
};

struct Inventory;

#[derive(Debug, PartialEq)]
struct Item {
    sku: String,
    quantity: u32,
}

impl Schema for Inventory {
    type Input = (Option<String>, Option<String>);
    type Record = Item;

    fn validate(&self, (sku, quantity): Self::Input) -> Result<Item, FieldError> {
        Ok(Item {
            sku: required("sku", sku)?,
            quantity: required("quantity", quantity)?
                .parse()
                .map_err(|_| FieldError::Invalid("quantity"))?,
        })
    }
}

fn job() -> Job<Inventory> {
    Job {
        source: Source {
            id: "inventory".into(),
            mode: SourceMode::Fixture,
        },
        schema: Inventory,
        limits: Limits {
            max_requests: 0,
            max_bytes: 100,
            max_concurrency: 0,
            max_duration: Duration::from_secs(1),
        },
    }
}

#[test]
fn accepts_zero_as_data_and_preserves_the_original_provenance() {
    let input = [(Some("part-a".into()), Some("0".into()))];
    let captured_at = Some(SystemTime::UNIX_EPOCH + Duration::from_secs(60));
    let usage = Usage {
        bytes: 100,
        elapsed: Duration::from_secs(1),
        ..Usage::default()
    };
    let batch = job().validate(input, captured_at, usage).unwrap();
    assert_eq!(
        batch.records,
        [Item {
            sku: "part-a".into(),
            quantity: 0
        }]
    );
    assert_eq!(batch.provenance.source, job().source);
    assert_eq!(batch.provenance.captured_at, captured_at);
    assert_eq!(batch.usage, usage);
}

#[test]
fn missing_and_mistyped_fields_identify_the_row_without_echoing_data() {
    let usage = Usage {
        bytes: 42,
        ..Usage::default()
    };
    for (value, reason) in [
        (None, FieldError::Missing("quantity")),
        (Some("not-a-number".into()), FieldError::Invalid("quantity")),
    ] {
        let rows = [
            (Some("a".into()), Some("12".into())),
            (Some("b".into()), value),
        ];
        let error = job().validate(rows, None, usage).unwrap_err();
        assert_eq!(
            error,
            Error::InvalidRecord {
                row: 2,
                reason,
                usage
            }
        );
        assert!(!error.to_string().contains("not-a-number"));
    }
}

#[test]
fn each_cap_is_checked_before_decoding_and_reports_usage() {
    for (usage, resource) in [
        (
            Usage {
                requests: 1,
                ..Usage::default()
            },
            Resource::Requests,
        ),
        (
            Usage {
                bytes: 101,
                ..Usage::default()
            },
            Resource::Bytes,
        ),
        (
            Usage {
                peak_concurrency: 1,
                ..Usage::default()
            },
            Resource::Concurrency,
        ),
        (
            Usage {
                elapsed: Duration::from_millis(1001),
                ..Usage::default()
            },
            Resource::Duration,
        ),
    ] {
        let error = job().validate([(None, None)], None, usage).unwrap_err();
        assert_eq!(error, Error::LimitExceeded { resource, usage });
    }
}
