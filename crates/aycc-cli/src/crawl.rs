use std::env;
use std::io::{self, Write};
use std::process::ExitCode;
use std::time::Duration;

use aycc_sources::web;
use clap::{Parser, error::ErrorKind};

#[derive(Parser)]
#[command(
    bin_name = "aycc crawl",
    about = "Fetch an authorized public HTTPS page, respecting robots.txt"
)]
struct Args {
    /// Public HTTPS URL, without credentials
    url: String,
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
    let mut request = match web::Request::new(&args.url) {
        Ok(request) => request,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::from(2);
        }
    };
    request.max_bytes = args.max_bytes;
    request.timeout = Duration::from_secs(args.timeout);
    match web::crawl(&request) {
        Ok(report) => {
            let mut out = io::stdout().lock();
            if serde_json::to_writer(&mut out, &report).is_err()
                || writeln!(out).and_then(|_| out.flush()).is_err()
            {
                eprintln!("error: could not write report");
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
