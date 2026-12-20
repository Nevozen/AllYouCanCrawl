# AllYouCanCrawl

A Rust crawler for repeatable, resource-aware extraction from authorized sources. CLI name: `aycc`.

**Status** • Use the CLI, [local dashboard and API](docs/API.md) or SDKs to extract structured records from permitted web pages, JSON or local files. The separate [Jeddah forecast](docs/JEDDAH.md) replays a synthetic seven-day fixture or uses authorized meteoblue basic-day access.

## Run the CLI

Install Rust stable. From the repository root:

```sh
cargo fetch --locked
cargo run --quiet --frozen -- --help
cargo run --quiet --frozen -- --version
cargo run --quiet --frozen -- crawl --help
cargo run --quiet --frozen -- forecast --source fixture --format json
cargo run --quiet --frozen -- forecast --source fixture --format csv
```

## Crawl a website

For a public HTTPS page you have permission to access, replace the example URL:

```sh
cargo run --quiet --frozen -- crawl https://example.org/ --max-bytes 4194304 --timeout 30
```

The JSON report includes source mode, per-page URL without query or fragment, capture time, media type, body size and total usage. The [web access policy](docs/decisions/0007-web-access.md) applies before fetching a page. A denied request or exhausted budget exits nonzero with diagnostics on stderr, not partial results. Never put credentials in URLs.

Try an offline example first:

```sh
cargo run --quiet --frozen -- crawl https://store.example/menu/ --input tests/fixtures/web/shop.html
```

`--input` uses the URL only as context for relative references. Imported files have no invented timestamp, no network requests and deterministic JSON. Use UTF-8 HTML, `.json` or `.txt`. See [web record formats](docs/WEB.md) for CSS, XPath, JSON, inference and local language examples.

```sh
cargo run --quiet --frozen -- crawl https://store.example/ --input tests/fixtures/web/menu.json --prompt "Ambil semua nama produk, harga dan ketersediaan stok"
cargo run --quiet --frozen -- crawl https://store.example/ --input tests/fixtures/web/shop.html --fields name,price --format csv
```

Use `--format json|csv|jsonl|markdown|sqlite` and `--output FILE` to [export web records](docs/decisions/0009-web-exports.md) to a new file. SQLite requires a file.

## Dashboard and API

```sh
cargo run --quiet --frozen -- serve --offline
```

Open `http://127.0.0.1:8787/` to inspect the example, run a file, filter records and download JSON. Omit `--offline` to allow authorized live URL jobs on a trusted machine. See [the dashboard, REST API and Python and JavaScript SDKs](docs/API.md).

## Forecasts

Both forecast options are required. JSON has a `records` array; CSV includes provenance on each row. See [the fixture export contract](docs/decisions/0003-forecast-export.md).

With an authorized `METEOBLUE_API_KEY` already supplied by your environment, `aycc forecast --source live --format json` makes one request against your quota. Live data reports provider classes, **not** verified icon counts. See [live access and limitations](docs/JEDDAH.md#authorized-live-input). Never pass the key as an argument.

`aycc` writes results to stdout and diagnostics to stderr. A usage error exits 2 without emitting data. Missing authorization, request, validation and output errors exit 1. A successful command exits 0.

## Getting started

- [Panduan awal untuk pemilik repo](START-HERE.md)
- [Codex instructions](AGENTS.md) · [Delivery workflow](docs/GITHUB.md)
- [Product](PRODUCT.md) · [Design](DESIGN.md) · [Roadmap](ROADMAP.md)
- [Jeddah acceptance test](docs/JEDDAH.md) · [Benchmark protocol](docs/BENCHMARKS.md)
- [Measured baselines](docs/BENCHMARKS.md#published-runs) · [Local regression checks](docs/BENCHMARKS.md#regression-checks)
- [Repository references](docs/REFERENCES.md) · [Attribution](ATTRIBUTION.md)
- [Contributing](CONTRIBUTING.md) · [Conventions](CONVENTIONS.md) · [Review](REVIEW.md)
- [Governance](GOVERNANCE.md) · [Security](SECURITY.md) · [Releases](RELEASING.md) · [Changelog](CHANGELOG.md)

Run the local checks with Python 3.10+, stable Rust, rustfmt and Clippy. Run `cargo fetch --locked` first on a new clone or when the lockfile changes.

```sh
python tools/dev/verify.py
```

This checks the required files, local documentation links, historical oracle and delivery tests, then runs rustfmt, Clippy and workspace tests offline. It needs no GitHub login or live weather API key. The same command runs in the `aycc-verify` job on pull requests to main, pushes to main and merge groups.
