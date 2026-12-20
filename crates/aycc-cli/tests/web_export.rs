use std::fs;
use std::path::Path;
use std::process::{Command, Output};

use rusqlite::Connection;
use serde_json::{Value, json};

const SOURCE: &str = "https://store.example/menu/";

fn run(input: &Path, format: &str, output: Option<&Path>) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_aycc"));
    cmd.args(["crawl", SOURCE, "--infer", "--input"])
        .arg(input)
        .args(["--format", format]);
    if let Some(path) = output {
        cmd.arg("--output").arg(path);
    }
    cmd.output().unwrap()
}

#[test]
fn all_formats_retain_row_order_values_and_provenance() {
    let input = Path::new(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../tests/fixtures/web/menu.json"
    ));
    let dir = tempfile::tempdir().unwrap();
    let text = |format| {
        let out = run(input, format, None);
        assert!(out.status.success(), "{out:?}");
        assert_eq!(out.stdout, run(input, format, None).stdout);
        String::from_utf8(out.stdout).unwrap()
    };
    let json: Value = serde_json::from_str(&text("json")).unwrap();
    let records = json["pages"][0]["records"].as_array().unwrap();
    assert_eq!(records.len(), 2);
    let lines: Vec<Value> = text("jsonl")
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    let csv_text = text("csv");
    let mut reader = csv::Reader::from_reader(csv_text.as_bytes());
    let header = reader.headers().unwrap().clone();
    let csv = reader
        .deserialize::<std::collections::HashMap<String, String>>()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(header.get(0), Some("available"));
    let md = text("markdown");
    let path = dir.path().join("products.sqlite");
    let out = run(input, "sqlite", Some(&path));
    assert!(out.status.success() && out.stdout.is_empty(), "{out:?}");
    let db = Connection::open(&path).unwrap();
    let mut statement = db
        .prepare(
            "SELECT record_json, source_mode, url FROM records ORDER BY page_index,record_index",
        )
        .unwrap();
    let rows = statement
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })
        .unwrap()
        .collect::<Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(
        (lines.len(), csv.len(), md.lines().count(), rows.len()),
        (2, 2, 4, 2)
    );
    for (i, (name, price)) in [("Kopi Susu", 18000), ("Teh Melati", 12000)]
        .into_iter()
        .enumerate()
    {
        assert_eq!(records[i]["name"], name);
        assert_eq!(records[i]["offer"]["price"], price);
        assert_eq!(lines[i]["record"], records[i]);
        assert_eq!(lines[i]["source_mode"], "imported");
        assert_eq!(lines[i]["url"], SOURCE);
        assert_eq!(lines[i]["record_index"], i + 1);
        assert_eq!(csv[i]["name"], name);
        assert_eq!(csv[i]["offer"], json!({"price":price}).to_string());
        assert_eq!(csv[i]["aycc_url"], SOURCE);
        assert_eq!(csv[i]["aycc_source_mode"], "imported");
        let line = md.lines().nth(i + 2).unwrap();
        assert!(line.contains(name) && line.contains(&price.to_string()) && line.contains(SOURCE));
        assert_eq!(
            serde_json::from_str::<Value>(&rows[i].0).unwrap(),
            records[i]
        );
        assert_eq!(rows[i].1, "imported");
        assert_eq!(rows[i].2, SOURCE);
    }
}

#[test]
fn tables_escape_untrusted_cells_and_exports_cannot_overwrite_files() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("edge.json");
    let source = json!([{"aycc_url": "raw", "math": "=1+2", "value":"one|two\n<script>"},
        {"x": -1, "math":"  @sum", "value":"a,\"b\""}]);
    fs::write(&input, source.to_string()).unwrap();
    let path = dir.path().join("new.csv");
    let out = run(&input, "csv", Some(&path));
    assert!(out.status.success() && out.stdout.is_empty(), "{out:?}");
    let mut csv = csv::Reader::from_path(&path).unwrap();
    assert_eq!(csv.headers().unwrap().get(0), Some("field.aycc_url"));
    let rows = csv.records().collect::<Result<Vec<_>, _>>().unwrap();
    assert_eq!(&rows[0][1], "'=1+2");
    assert_eq!(&rows[1][1], "'  @sum");
    assert_eq!(&rows[1][2], "a,\"b\"");
    assert_eq!(&rows[1][3], "-1");
    let md = String::from_utf8(run(&input, "md", None).stdout).unwrap();
    assert!(md.contains("one\\|two<br>&lt;script&gt;"));
    let original = fs::read(&path).unwrap();
    assert!(!run(&input, "sqlite", Some(&path)).status.success());
    assert_eq!(fs::read(&path).unwrap(), original);
    assert_eq!(run(&input, "sqlite", None).status.code(), Some(2));
    let invalid = dir.path().join("invalid.json");
    fs::write(&invalid, "[1]").unwrap();
    let absent = dir.path().join("absent.json");
    assert!(!run(&invalid, "json", Some(&absent)).status.success());
    assert!(!absent.exists());
}
