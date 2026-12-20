# AllYouCanCrawl

A planned Rust crawler for repeatable, resource-aware extraction from authorized sources. CLI name: `aycc`.

**Status** • `aycc` exports a [synthetic Jeddah airport forecast](docs/JEDDAH.md) as JSON or CSV. This is an offline replay for 2026-12-20 through 2026-12-26, not a current forecast. Live sources are not implemented. No performance results are claimed.

## Run the CLI

Install Rust stable. From the repository root:

```sh
cargo fetch --locked
cargo run --quiet --frozen -- --help
cargo run --quiet --frozen -- --version
cargo run --quiet --frozen -- forecast --source fixture --format json
cargo run --quiet --frozen -- forecast --source fixture --format csv
```

Both forecast options are required. Each format identifies the fixture, station, time zone and synthetic capture instant. JSON has a `records` array; CSV includes provenance on each row. See [the export contract](docs/decisions/0003-forecast-export.md).

`aycc` writes results to stdout and diagnostics to stderr. A usage error (including `--source live`) exits 2 without emitting data. A validation or output error exits 1. A successful command exits 0.

## Getting started

- [Panduan awal untuk pemilik repo](START-HERE.md)
- [Codex instructions](AGENTS.md) · [Delivery workflow](docs/GITHUB.md)
- [Product](PRODUCT.md) · [Design](DESIGN.md) · [Roadmap](ROADMAP.md)
- [Jeddah acceptance test](docs/JEDDAH.md) · [Benchmark plan](docs/BENCHMARKS.md)
- [Repository references](docs/REFERENCES.md) · [Attribution](ATTRIBUTION.md)
- [Contributing](CONTRIBUTING.md) · [Conventions](CONVENTIONS.md) · [Review](REVIEW.md)
- [Governance](GOVERNANCE.md) · [Security](SECURITY.md) · [Releases](RELEASING.md) · [Changelog](CHANGELOG.md)

Run the local checks with Python 3.10+, stable Rust, rustfmt and Clippy. Run `cargo fetch --locked` first on a new clone or when the lockfile changes.

```sh
python tools/dev/verify.py
```

This checks the required files, local documentation links, historical oracle and delivery tests, then runs rustfmt, Clippy and workspace tests offline. It needs no GitHub login or live weather API key. The same command runs in the `aycc-verify` job on pull requests to main, pushes to main and merge groups.
