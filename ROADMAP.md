# Roadmap

Each row is one independently deliverable PR. Mark a row **Done** in its own PR only when the acceptance test passes. Keep IDs stable. Later work starts from updated main.

| ID | Branch | Acceptance |
| --- | --- | --- |
| P00 | `chore/project-foundation` | **Done.** Install these documents, CI and workflow helpers. Demonstrate a passing project check. |
| P01 | `chore/rust-workspace` | **Done.** Add root Cargo workspace, lockfile, aycc-core and aycc-cli. Verify help, version, invalid input and offline CI. |
| P02 | `feat/typed-records` | **Done.** Define generic source, schema, provenance, limits and errors. Test valid and missing fields without provider imports. |
| P03 | `feat/jeddah-fixture` | **Done.** Build an independent provider-shaped input fixture and adapter. Match the checked-in 7 dates and 21 values. Reject malformed and stale samples. |
| P04 | `feat/forecast-export` | **Done.** Expose the fixture through CLI, JSON and CSV, with explicit source mode and deterministic tests. |
| P05 | `feat/meteoblue-live` | **Done.** Add authorized basic-day input with timeouts and redacted errors. Test with a local mock. Document any pending live comparison. |
| P06 | `feat/bounded-http` | **Done.** Evaluate Spider in an isolated adapter with a local pagination workload, deduplication, request caps and a second schema. |
| P07 | `perf/benchmark-baseline` | **Done.** Publish equivalent-workload cold and warm baselines plus a reproducible command and raw metrics. |
| P08 | `perf/incremental-fetch` | **Done.** Measure conditional refresh against controlled update rates. Prove changed records remain fresh. |
| P09 | `feat/adaptive-execution` | **Done.** Choose the lowest-cost permitted method that passes schema checks. Report fallback reasons. |
| P10 | `perf/regression-checks` | **Done.** Establish variance on stable hardware and add a regression check with reruns and a correctness gate. |
| P11 | `feat/url-input` | **Done.** Accept one public HTTPS seed, check robots and enforce request, body and time limits. |
| P12 | `feat/html-records` | **Done.** Extract text, tables, images and metadata from static HTML; replay local input offline. |
| P13 | `feat/link-discovery` | **Done.** Traverse bounded same-origin links once in deterministic order. |
| P14 | `feat/selectors` | **Done.** Select rows and fields with CSS and XPath without writing Rust. |
| P15 | `feat/json-records` | **Done.** Extract records from documented JSON responses. |
| P16 | `feat/pagination` | **Done.** Follow next pages and cursor tokens under the original limits. |
| P17 | `feat/rendering` | **Done.** Offer opt-in isolated JavaScript rendering without unconstrained browser traffic. |
| P18 | `feat/schema-detection` | **Done.** Detect record shapes, field types and missing values. |
| P19 | `feat/language-extraction` | **Done.** Translate natural-language extraction requests to explicit fields. |
| P20 | `feat/persistent-refresh` | **Done.** Persist permitted validators and revalidate pages before reusing data. |
| P21 | `feat/web-export` | **Done.** Export validated web records as JSON, CSV, JSONL, Markdown and SQLite. |
| P22 | `feat/local-api` | **Done.** Expose bounded jobs through a local REST API and Python and JavaScript clients. |
| P23 | `feat/dashboard` | **Done.** Run jobs and inspect results in a local dashboard. |
| P24 | `perf/web-benchmarks` | **Done.** Measure equivalent extraction methods with offline correctness checks and [publish raw data](docs/bench/p24-web/README.md). |

Dependencies run top to bottom. Track specific bottlenecks discovered during P07 as separate PRs. Avoid opening placeholder implementation branches before their work starts.
