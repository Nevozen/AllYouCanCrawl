use std::env;
use std::error::Error;
use std::io::{self, Write};
use std::process::ExitCode;

use aycc_sources::jeddah;
use export::Format;

mod export;

const HELP: &str = "AllYouCanCrawl - structured records from authorized sources

Usage: aycc forecast --source fixture --format <json|csv>
       aycc --help | --version

Forecast:
  --source fixture  Replay seven synthetic Jeddah airport days offline (not live)
  --format FORMAT   Write JSON or CSV to stdout: json, csv

Options:
  -h, --help     Print help
  -V, --version  Print version";

enum Command {
    Help,
    Version,
    Forecast(Format),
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
        ["forecast", "--source", "fixture", "--format", format]
        | ["forecast", "--format", format, "--source", "fixture"] => match *format {
            "json" => Ok(Command::Forecast(Format::Json)),
            "csv" => Ok(Command::Forecast(Format::Csv)),
            _ => Err("expected --format json or --format csv"),
        },
        ["forecast", ..] => Err("forecast requires --source fixture and --format json or csv"),
        _ => Err("expected forecast, --help or --version"),
    }
}

fn run(command: Command) -> Result<(), Box<dyn Error>> {
    let mut out = io::stdout().lock();
    match command {
        Command::Help => writeln!(out, "{HELP}")?,
        Command::Version => writeln!(out, "aycc {}", aycc_core::VERSION)?,
        Command::Forecast(format) => export::write(&jeddah::fixture()?, format, &mut out)?,
    }
    out.flush()?;
    Ok(())
}

fn main() -> ExitCode {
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
