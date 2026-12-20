use std::collections::BTreeSet;
use std::error::Error;
use std::io::{self, BufWriter, Write};
use std::path::Path;

use aycc_sources::web::{Record, Report};
use chrono::{DateTime, SecondsFormat, Utc};
use clap::ValueEnum;
use rusqlite::{Connection, OpenFlags, params};
use serde::Serialize;
use serde_json::Value;
use tempfile::NamedTempFile;

#[derive(Clone, Copy, ValueEnum)]
pub enum Format {
    Json,
    Csv,
    Jsonl,
    #[value(alias = "md")]
    Markdown,
    Sqlite,
}

#[derive(Serialize)]
struct Row<'a> {
    source_mode: &'a str,
    url: &'a str,
    page_index: usize,
    record_index: usize,
    captured_at: Option<String>,
    revalidated_at: Option<String>,
    discovery_limited: bool,
    record: &'a Record,
}

fn timestamp(time: DateTime<Utc>) -> String {
    time.to_rfc3339_opts(SecondsFormat::AutoSi, true)
}

fn rows(report: &Report) -> impl Iterator<Item = Row<'_>> {
    report.pages.iter().enumerate().flat_map(move |(p, page)| {
        page.records.iter().enumerate().map(move |(i, record)| Row {
            source_mode: report.source_mode,
            url: &page.url,
            page_index: p + 1,
            record_index: i + 1,
            captured_at: page.captured_at.map(timestamp),
            revalidated_at: page.revalidated_at.map(timestamp),
            discovery_limited: report.discovery_limited,
            record,
        })
    })
}

pub fn write(report: &Report, format: Format, output: Option<&Path>) -> Result<(), Box<dyn Error>> {
    let Some(path) = output else {
        return Ok(text(report, format, io::stdout().lock())?);
    };
    let directory = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = NamedTempFile::new_in(directory)?;
    if matches!(format, Format::Sqlite) {
        sqlite(report, file.path())?;
    } else {
        text(report, format, file.as_file_mut())?;
    }
    file.as_file().sync_all()?;
    file.persist_noclobber(path)?;
    Ok(())
}

fn text(report: &Report, format: Format, out: impl Write) -> io::Result<()> {
    let mut out = BufWriter::new(out);
    match format {
        Format::Json => {
            serde_json::to_writer(&mut out, report)?;
            writeln!(out)?;
        }
        Format::Jsonl => {
            for row in rows(report) {
                serde_json::to_writer(&mut out, &row)?;
                writeln!(out)?;
            }
        }
        Format::Csv => {
            let mut writer = csv::Writer::from_writer(&mut out);
            table(report, true, |cells| Ok(writer.write_record(cells)?))?;
            writer.flush()?;
        }
        Format::Markdown => {
            let mut header = true;
            table(report, false, |cells| {
                write!(out, "|")?;
                for value in &cells {
                    write!(out, " {} |", markdown(value))?;
                }
                writeln!(out)?;
                if header {
                    writeln!(out, "|{}", " --- |".repeat(cells.len()))?;
                    header = false;
                }
                Ok(())
            })?;
        }
        Format::Sqlite => return Err(io::Error::other("SQLite requires a file")),
    }
    out.flush()
}

fn display(text: &str, csv: bool) -> String {
    // Quoting a CSV field alone does not stop spreadsheet formula evaluation.
    if csv
        && (text.trim_start().starts_with(['=', '+', '-', '@'])
            || text.starts_with(['\t', '\r', '\n']))
    {
        format!("'{text}")
    } else {
        text.to_owned()
    }
}

fn table(
    report: &Report,
    csv: bool,
    mut emit: impl FnMut(Vec<String>) -> io::Result<()>,
) -> io::Result<()> {
    let mut fields = BTreeSet::new();
    let mut count = 0usize;
    for record in report.pages.iter().flat_map(|p| &p.records) {
        count += 1;
        fields.extend(record.keys());
        if fields.len() > 1024 || count.saturating_mul(fields.len() + 7) > 2_000_000 {
            return Err(io::Error::other("table too large"));
        }
    }
    let mut header: Vec<_> = fields
        .iter()
        .map(|key| {
            if key.starts_with("aycc_") || key.starts_with("field.") {
                format!("field.{key}")
            } else {
                display(key, csv)
            }
        })
        .collect();
    header.extend(
        [
            "aycc_source_mode",
            "aycc_url",
            "aycc_page",
            "aycc_record",
            "aycc_captured_at",
            "aycc_revalidated_at",
            "aycc_discovery_limited",
        ]
        .map(String::from),
    );
    emit(header)?;
    for row in rows(report) {
        let mut cells: Vec<_> = fields
            .iter()
            .map(|key| match row.record.get(*key) {
                None | Some(Value::Null) => String::new(),
                Some(Value::String(text)) => display(text, csv),
                Some(value) => value.to_string(),
            })
            .collect();
        cells.extend([
            row.source_mode.to_owned(),
            row.url.to_owned(),
            row.page_index.to_string(),
            row.record_index.to_string(),
            row.captured_at.unwrap_or_default(),
            row.revalidated_at.unwrap_or_default(),
            row.discovery_limited.to_string(),
        ]);
        emit(cells)?;
    }
    Ok(())
}

fn markdown(input: &str) -> String {
    let mut out = String::new();
    for c in input.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\n' => out.push_str("<br>"),
            '\r' => out.push_str("&#13;"),
            '\\' | '|' | '`' | '[' | ']' | '*' | '_' | '~' => {
                out.push('\\');
                out.push(c);
            }
            _ => out.push(c),
        }
    }
    out
}

fn sqlite(report: &Report, path: &Path) -> Result<(), Box<dyn Error>> {
    let mut db = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    let transaction = db.transaction()?;
    transaction.execute_batch(
        "CREATE TABLE records (
            page_index INTEGER NOT NULL, record_index INTEGER NOT NULL,
            source_mode TEXT NOT NULL, url TEXT NOT NULL, captured_at TEXT, revalidated_at TEXT,
            discovery_limited INTEGER NOT NULL, record_json TEXT NOT NULL CHECK(json_valid(record_json)),
            PRIMARY KEY(page_index, record_index)
        ) STRICT, WITHOUT ROWID;"
    )?;
    {
        let mut insert =
            transaction.prepare("INSERT INTO records VALUES (?1,?2,?3,?4,?5,?6,?7,?8)")?;
        for row in rows(report) {
            insert.execute(params![
                row.page_index as i64,
                row.record_index as i64,
                row.source_mode,
                row.url,
                row.captured_at,
                row.revalidated_at,
                row.discovery_limited,
                serde_json::to_string(row.record)?
            ])?;
        }
    }
    transaction.commit()?;
    db.close().map_err(|(_, error)| error)?;
    Ok(())
}
