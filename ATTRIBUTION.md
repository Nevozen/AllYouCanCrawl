# Attribution

The [reference index](docs/REFERENCES.md) records upstream inspiration. No code from the reference repositories is bundled here. The [Jeddah oracle](docs/JEDDAH.md) is a manual transcription of the owner's supplied meteoblue screenshot for testing. The provider-shaped JSON is a synthetic example, not a downloaded response.

The source adapter and CLI use [Chrono](https://crates.io/crates/chrono), [Serde](https://crates.io/crates/serde) and [serde_json](https://crates.io/crates/serde_json) as unmodified Cargo dependencies (MIT or Apache-2.0). The CLI also uses [csv](https://crates.io/crates/csv) (Unlicense or MIT). [Cargo.lock](Cargo.lock) records exact versions, sources and checksums. Review transitive notices with `cargo metadata --frozen --format-version 1` before distribution.

Before importing code, assets or datasets, record the source URL, exact revision, files, license, modifications and notices. Check the license at the chosen revision. Preserve all required notices. Recheck the terms before distributing any provider data.

The owner has not selected an outbound license. Do not imply this starter grants an open-source license or choose one silently. Review licensing before public distribution.

Web commands use [clap](https://crates.io/crates/clap), [url](https://crates.io/crates/url) and [ureq](https://crates.io/crates/ureq) (MIT or Apache-2.0) and [robotstxt](https://crates.io/crates/robotstxt) (Apache-2.0) via Cargo.

HTML processing uses [parsec-web](https://crates.io/crates/parsec-web) 0.3.1 (Apache-2.0). The example shop is hand-authored.

Optional inline rendering uses the separately installed [Playwright for Python](https://github.com/microsoft/playwright-python) 1.59.0 (Apache-2.0). No browser or Playwright distribution is bundled.

Web snapshots use [rusqlite](https://crates.io/crates/rusqlite) (MIT) with bundled [SQLite](https://www.sqlite.org/copyright.html) (public domain) and [BLAKE3](https://crates.io/crates/blake3) (Apache-2.0 or CC0-1.0).

The local HTTP service uses [Axum](https://crates.io/crates/axum) and [Tokio](https://crates.io/crates/tokio) (MIT). The two SDKs use their language runtimes only.

The dashboard bundles the unmodified DM Sans Latin variable weight webfont from [Fontsource DM Sans 5.3.1](https://www.npmjs.com/package/@fontsource-variable/dm-sans/v/5.3.1), copyright The DM Sans Project Authors. See the [SIL Open Font License 1.1](crates/aycc-cli/dashboard/OFL.txt), also available at `/OFL.txt` on the local service. Icons, illustration and example records are original.
