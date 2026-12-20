use std::env;
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use aycc_sources::web;
use clap::{Parser, error::ErrorKind};

use crate::web_export::{self, Format};

#[derive(Parser)]
#[command(
    bin_name = "aycc crawl",
    about = "Fetch an authorized public HTTPS page, respecting robots.txt"
)]
struct Args {
    /// Public HTTPS URL, without credentials
    url: String,
    /// Read permitted HTML, JSON or plain text instead of using the network
    #[arg(long)]
    input: Option<PathBuf>,
    /// Export format; SQLite requires --output
    #[arg(long, value_enum, default_value = "json")]
    format: Format,
    /// Write to a new file instead of stdout; never overwrite an existing file
    #[arg(short, long)]
    output: Option<PathBuf>,
    /// Revalidate permitted public snapshots before reusing their bodies
    #[arg(long, conflicts_with_all = ["input", "render"])]
    incremental: bool,
    /// Dedicated private snapshot directory (default: .aycc/cache)
    #[arg(long, requires = "incremental")]
    cache_dir: Option<PathBuf>,
    /// Render one permitted HTML page in sandboxed offline Chromium
    #[arg(long)]
    render: bool,
    /// Wait for this CSS selector in the rendered document
    #[arg(long, requires = "render")]
    wait_for: Option<String>,
    /// JSON Pointer to the object or array to extract
    #[arg(long)]
    items: Option<String>,
    /// Required columns: name,price or alias=/nested/value
    #[arg(long, value_delimiter = ',')]
    fields: Vec<String>,
    /// Request common product or article fields in Indonesian or English
    #[arg(long, conflicts_with_all = ["fields", "row", "row_xpath", "css", "xpath"])]
    prompt: Option<String>,
    /// Detect structured rows and report observed types, missing and null counts
    #[arg(long)]
    infer: bool,
    /// CSS selector for repeated row elements
    #[arg(long, alias = "selector", conflicts_with = "row_xpath")]
    row: Option<String>,
    /// XPath for repeated row elements
    #[arg(long)]
    row_xpath: Option<String>,
    /// Required field: name=CSS, optionally ending in ::attr(key)
    #[arg(long, value_name = "NAME=CSS")]
    css: Vec<String>,
    /// Required field: name=XPath, relative to each row
    #[arg(long, value_name = "NAME=XPATH")]
    xpath: Vec<String>,
    /// Follow internal links up to this many pages, including the seed
    #[arg(long, default_value_t = 1, value_parser = clap::value_parser!(u32).range(1..=1000))]
    max_pages: u32,
    /// Follow only this CSS next link or JSON Pointer to a next URL
    #[arg(long, conflicts_with = "input")]
    next: Option<String>,
    /// Place the JSON next value into this query parameter instead of using a URL
    #[arg(long, requires = "next")]
    cursor_param: Option<String>,
    /// Maximum link distance from the seed
    #[arg(long, default_value_t = 4, value_parser = clap::value_parser!(u32).range(0..=1000))]
    max_depth: u32,
    /// Total body budget, including robots.txt
    #[arg(long, default_value_t = 4_194_304, value_parser = clap::value_parser!(u64).range(1..=67_108_864))]
    max_bytes: u64,
    /// Total time in seconds
    #[arg(long, default_value_t = 30, value_parser = clap::value_parser!(u64).range(1..=300))]
    timeout: u64,
}

pub fn command() -> ExitCode {
    let args = match Args::try_parse_from(env::args_os().skip(1)) {
        Ok(args) => args,
        Err(e) if e.kind() == ErrorKind::DisplayHelp => {
            return if e.print().is_ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            };
        }
        Err(_) => {
            eprintln!("error: invalid crawl arguments; see aycc crawl --help");
            return ExitCode::from(2);
        }
    };
    if matches!(args.format, Format::Sqlite) && args.output.is_none() {
        eprintln!("error: SQLite requires --output");
        return ExitCode::from(2);
    }
    if args
        .output
        .as_ref()
        .is_some_and(|path| path.try_exists().unwrap_or(true))
    {
        eprintln!("error: output path exists or is inaccessible");
        return ExitCode::FAILURE;
    }
    let mut request = match web::Request::new(&args.url) {
        Ok(request) => request,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    request.selection = match web::Selection::compile(
        args.row.as_deref(),
        args.row_xpath.as_deref(),
        &args.css,
        &args.xpath,
    ) {
        Ok(selection) => selection,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(2);
        }
    };
    let projection = match &args.prompt {
        Some(text) => web::Projection::from_prompt(args.items.as_deref(), text),
        None => web::Projection::new(args.items.as_deref(), &args.fields),
    };
    request.projection = match projection {
        Ok(fields) => fields,
        Err(error) => {
            eprintln!("error: {error}");
            return ExitCode::from(2);
        }
    };
    request.pagination =
        match web::Pagination::new(args.next.as_deref(), args.cursor_param.as_deref()) {
            Ok(pagination) => pagination,
            Err(error) => {
                eprintln!("error: {error}");
                return ExitCode::from(2);
            }
        };
    if args.render {
        request.render = match web::Render::new(args.wait_for) {
            Ok(render) => Some(render),
            Err(error) => {
                eprintln!("error: {error}");
                return ExitCode::from(2);
            }
        };
    }
    request.max_bytes = args.max_bytes;
    if args.incremental {
        request.cache_dir = Some(args.cache_dir.unwrap_or_else(|| ".aycc/cache".into()));
    }
    request.infer = args.infer || args.prompt.is_some();
    request.max_pages = args.max_pages as usize;
    request.max_depth = args.max_depth;
    request.timeout = Duration::from_secs(args.timeout);
    let result = if let Some(path) = args.input {
        let mut bytes = Vec::new();
        let limit = args.max_bytes.min(4 * 1024 * 1024);
        if File::open(&path)
            .and_then(|file| file.take(limit + 1).read_to_end(&mut bytes))
            .is_err()
        {
            eprintln!("error: cannot read input file");
            return ExitCode::FAILURE;
        }
        let media_type = match path.extension().and_then(|e| e.to_str()) {
            Some("txt") => "text/plain",
            Some("json") => "application/json",
            _ => "text/html",
        };
        web::replay(&request, media_type, &bytes)
    } else {
        web::crawl(&request)
    };
    match result {
        Ok(report) => {
            if web_export::write(&report, args.format, args.output.as_deref()).is_err() {
                eprintln!("error: could not export report; check format limits and destination");
                return ExitCode::FAILURE;
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
