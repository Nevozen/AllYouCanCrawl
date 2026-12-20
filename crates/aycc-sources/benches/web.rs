//! Compare repeat extractions only within one representation of the menu.

use std::env;
use std::hint::black_box;
use std::time::Instant;

use aycc_sources::web::{Projection, Record, Request, Selection, replay};
use serde_json::{Value, json};

mod worker;

const URL: &str = "https://store.example/menu/";
const HTML: &[u8] = include_bytes!("../../../tests/fixtures/web/shop.html");
const JSON: &[u8] = include_bytes!("../../../tests/fixtures/web/menu.json");
const METHODS: [(&str, &str); 7] = [
    ("html", "css"),
    ("html", "xpath"),
    ("html", "infer"),
    ("html", "prompt"),
    ("json", "pointer"),
    ("json", "infer"),
    ("json", "prompt"),
];

fn configure(phase: &str, method: &str) -> Request {
    assert!(METHODS.contains(&(phase, method)));
    let mut request = Request::new(URL).unwrap();
    request.infer = true;
    match (phase, method) {
        (_, "prompt") => {
            request.projection =
                Projection::from_prompt(None, "Ambil nama produk dan harga").unwrap();
        }
        ("html", "css") => {
            request.selection = Selection::compile(
                Some(".product"),
                None,
                &["name=.name".into(), "price=.price".into()],
                &[],
            )
            .unwrap();
        }
        ("html", "xpath") => {
            request.selection = Selection::compile(
                None,
                Some("//article"),
                &[],
                &["name=.//h2".into(), "price=.//span".into()],
            )
            .unwrap();
        }
        ("html", "infer") => {
            request.projection = Projection::new(None, &["name".into(), "price".into()]).unwrap();
        }
        ("json", method) => {
            let items = (method == "pointer").then_some("/data/items");
            request.projection =
                Projection::new(items, &["name".into(), "price=/offer/price".into()]).unwrap();
        }
        _ => unreachable!(),
    }
    request
}

fn expected(html: bool) -> [Record; 2] {
    [("Kopi Susu", 18000), ("Teh Melati", 12000)].map(|(name, price)| {
        Record::from_iter([
            ("name".into(), Value::from(name)),
            (
                "price".into(),
                if html {
                    Value::from(price.to_string())
                } else {
                    Value::from(price)
                },
            ),
        ])
    })
}

fn trial(request: &Request, phase: &str, records: &[Record], count: u64, setup_s: f64) -> Value {
    let (media, data, price_type) = if phase == "html" {
        ("text/html", HTML, "string")
    } else {
        ("application/json", JSON, "integer")
    };
    let mut decoded_bytes = 0;
    let mut validated = 0;
    for _ in 0..count {
        let report = replay(request, media, black_box(data)).expect("complete local replay");
        assert_eq!(report.source_mode, "imported");
        assert_eq!(report.requests, 0);
        assert_eq!(report.bytes, data.len() as u64);
        assert!(!report.discovery_limited && report.refresh.is_none());
        assert_eq!(report.pages.len(), 1);
        let page = &report.pages[0];
        assert_eq!(page.url, URL);
        assert_eq!(page.content_type, media);
        assert!(
            page.captured_at.is_none()
                && page.revalidated_at.is_none()
                && page.rendered_bytes.is_none()
        );
        assert_eq!(page.body_bytes, data.len());
        assert_eq!(page.records, records);
        let schema = report.schema.expect("inferred schema");
        assert_eq!((schema.rows, schema.fields.len()), (2, 2));
        for (field, kind) in [("name", "string"), ("price", price_type)] {
            let column = &schema.fields[field];
            assert_eq!((column.present, column.nulls, column.missing), (2, 0, 0));
            assert!(column.types.iter().copied().eq([kind]));
        }
        decoded_bytes += report.bytes;
        validated += page.records.len();
    }
    json!({
        "records": validated, "decoded_bytes": decoded_bytes, "requests": 0, "errors": 0,
        "body_bytes": 0, "not_modified": 0, "sent_bytes": 0, "received_bytes": 0,
        "persisted_bytes": 0, "retained_bytes": 0, "setup_s": setup_s,
    })
}

fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    if args.first().is_none_or(|a| a != "--measure") {
        for (phase, method) in METHODS {
            trial(
                &configure(phase, method),
                phase,
                &expected(phase == "html"),
                1,
                0.0,
            );
        }
        return;
    }
    let phase = &args[2];
    let count = args[3].parse().expect("replays per sample");
    worker::wait("start");
    let start = Instant::now();
    let request = configure(phase, &args[1]);
    let setup_s = start.elapsed().as_secs_f64();
    let records = expected(phase == "html");
    trial(&request, phase, &records, 1, setup_s);
    worker::measure(|| trial(&request, phase, &records, count, setup_s));
}
