# AllYouCanCrawl

A planned Rust crawler for repeatable, resource-aware extraction from authorized sources. CLI name: `aycc`.

**Status** • The project foundation includes contributor guidance, GitHub delivery tooling and a historical reference dataset. The Rust workspace and live connector are roadmap items. No performance results are claimed.

## Getting started

- [Panduan awal untuk pemilik repo](START-HERE.md)
- [Codex instructions](AGENTS.md) · [Delivery workflow](docs/GITHUB.md)
- [Product](PRODUCT.md) · [Design](DESIGN.md) · [Roadmap](ROADMAP.md)
- [Jeddah acceptance test](docs/JEDDAH.md) · [Benchmark plan](docs/BENCHMARKS.md)
- [Repository references](docs/REFERENCES.md) · [Attribution](ATTRIBUTION.md)
- [Contributing](CONTRIBUTING.md) · [Conventions](CONVENTIONS.md) · [Review](REVIEW.md)
- [Governance](GOVERNANCE.md) · [Security](SECURITY.md) · [Releases](RELEASING.md) · [Changelog](CHANGELOG.md)

Run the local checks from the repository root with Python 3.10+.

```sh
python tools/dev/verify.py
```

This checks the required files, local documentation links, historical oracle and delivery tests. It needs no GitHub login or live weather API key. The same command runs in the `aycc-verify` job on pull requests to main, pushes to main and merge groups. Rust checks activate when the root Cargo.toml lands.
