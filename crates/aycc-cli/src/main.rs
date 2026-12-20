use std::env;
use std::error::Error;
use std::ffi::OsStr;
use std::io::{self, Write};
use std::process::ExitCode;

use aycc_sources::jeddah;
use export::Format;

mod api;
mod crawl;
mod export;
mod web_export;

const HELP: &str = "AllYouCanCrawl - structured records from authorized sources

Usage: aycc forecast --source fixture --format <json|csv>
       aycc forecast --source live --format <json|csv>
       aycc crawl <URL> [options]    See aycc crawl --help
       aycc serve [options]          See aycc serve --help
       aycc --help | --version

Forecast:
  --source fixture  Replay seven synthetic Jeddah airport days offline (not live)
  --source live     Request authorized meteoblue basic-day data using METEOBLUE_API_KEY
  --format FORMAT   Write JSON or CSV to stdout: json, csv

Options:
  -h, --help     Print help
  -V, --version  Print version";

enum Command {
    Help,
    Version,
    Fixture(Format),
    Live(Format),
}

fn parse_command() -> Result<Command, &'static str> {
    let raw: Vec<_> = env::args_os().skip(1).collect();
    let args = raw
        .iter()
        .map(|s| s.to_str())
        .collect::<Option<Vec<_>>>()
        .ok_or("arguments must be valid UTF-8")?;
    match args.as_slice() {
        ["-h" | "--help"] | ["forecast", "-h" | "--help"] => Ok(Command::Help),
        ["-V" | "--version"] => Ok(Command::Version),
        ["forecast", "--source", source, "--format", format]
        | ["forecast", "--format", format, "--source", source] => {
            let format = match *format {
                "json" => Format::Json,
                "csv" => Format::Csv,
                _ => return Err("expected --format json or --format csv"),
            };
            match *source {
                "fixture" => Ok(Command::Fixture(format)),
                "live" => Ok(Command::Live(format)),
                _ => Err("expected --source fixture or --source live"),
            }
        }
        ["forecast", ..] => Err("forecast requires --source and --format"),
        _ => Err("expected forecast, crawl, serve, --help or --version"),
    }
}

fn run(command: Command) -> Result<(), Box<dyn Error>> {
    let mut out = io::stdout().lock();
    match command {
        Command::Help => writeln!(out, "{HELP}")?,
        Command::Version => writeln!(out, "aycc {}", aycc_core::VERSION)?,
        Command::Fixture(format) => export::write(&jeddah::fixture()?, format, &mut out)?,
        Command::Live(format) => export::write(&jeddah::live()?, format, &mut out)?,
    }
    out.flush()?;
    Ok(())
}

fn main() -> ExitCode {
    match env::args_os().nth(1).as_deref() {
        Some(name) if name == OsStr::new("crawl") => return crawl::command(),
        Some(name) if name == OsStr::new("serve") => return api::command(),
        _ => {}
    }
    let command = match parse_command() {
        Ok(command) => command,
        Err(reason) => {
            eprintln!("error: {reason}\n\n{HELP}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = run(command) {
        eprintln!("error: {error}");
        return ExitCode::FAILURE;
    }
    ExitCode::SUCCESS
}
