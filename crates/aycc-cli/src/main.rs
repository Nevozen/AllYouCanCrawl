use std::env;
use std::ffi::OsStr;
use std::io::{self, Write};
use std::process::ExitCode;

const HELP: &str = "AllYouCanCrawl - structured records from authorized sources

Usage: aycc --help | --version

Options:
  -h, --help     Print help
  -V, --version  Print version";

fn main() -> io::Result<ExitCode> {
    let mut args = env::args_os().skip(1);
    let mut out = io::stdout().lock();
    match (args.next().as_deref().and_then(OsStr::to_str), args.next()) {
        (Some("-h" | "--help"), None) => writeln!(out, "{HELP}")?,
        (Some("-V" | "--version"), None) => writeln!(out, "aycc {}", aycc_core::VERSION)?,
        _ => {
            eprintln!("error: expected --help or --version\n\n{HELP}");
            return Ok(ExitCode::from(2));
        }
    }
    Ok(ExitCode::SUCCESS)
}
