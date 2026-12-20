# AllYouCanCrawl

A planned Rust crawler for repeatable, resource-aware extraction from authorized sources. CLI name: `aycc`.

**Status** • `aycc-core` validates typed records and `aycc-sources` replays a [synthetic Jeddah forecast](docs/JEDDAH.md) offline. The `aycc` command supports help and version. Live sources are not implemented. No performance results are claimed.

## Run the CLI

Install Rust stable. From the repository root:

```sh
cargo fetch --locked
cargo run --frozen -- --help
cargo run --frozen -- --version
```

`aycc` writes help and version to stdout. Missing, unknown or extra arguments return exit code 2 with usage on stderr.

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
