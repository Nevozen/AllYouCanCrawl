# Architecture

Use a small Cargo workspace. Create each crate when its first consumer exists.

| Planned module | Responsibility | Boundary |
| --- | --- | --- |
| crates/aycc-core | Job, budget, record, evidence and typed errors | No provider constants or network clients |
| crates/aycc-cli | Arguments, JSON/CSV, exit codes and diagnostics | Machine output on stdout, progress on stderr |
| crates/aycc-sources | Adapters for fixtures, documented feeds and permitted pages | Source-specific fields stay here |
| crates/aycc-engine | Bounded fetch, backpressure, retry and cancellation | Enforce policy before requests and redirects |
| crates/aycc-store | Optional cache, revalidation and recovery | Honour retention and deletion policy |
| tools/dev and tools/ci | Delivery and validation | No dependency from runtime crates |
| tests/fixtures and benches | Deterministic examples and workload definitions | Independent expected output and input |

## Execution

1. Validate the target, method, allowed hosts, output schema, time zone and limits.
2. Select an explicit authorized source. Reuse a valid snapshot only when policy and freshness allow. Track bytes and elapsed time across attempts.
3. Stream bounded batches. Keep queues bounded, limit per-host concurrency and honor Retry-After. Stop at the job limit. Surface partial completion explicitly.
4. Normalize fields and validate dates, units, identity, uniqueness and count. Include timestamps and source mode. Never silently switch from live results to sample data.
5. Export stable records and aggregate metrics. Cache only when permitted. Keep browser processes outside the default path.

## First decisions

Start with CLI and fixtures. Evaluate Spider as a library against a minimal HTTP baseline before committing to it. Compare generated-client setup and actual repeated execution separately. Keep reusable source descriptions declarative. Do not run arbitrary generated code from fetched content. Add an architecture decision record in docs/decisions/ when data formats or major dependencies change.

## Typed records

`aycc-core` validates a bounded batch with `Job { source, schema, limits }`. Adapters supply the input rows, the original capture time if known and a usage snapshot. See [the typed batch decision](docs/decisions/0001-typed-batches.md) and [a complete inventory example](crates/aycc-core/tests/records.rs).

## Paginated jobs

`aycc_engine::crawl` accepts a `Job`, a preauthorized `Transport`, a first page number and a depth cap. See [the catalog tests](crates/aycc-sources/tests/pagination.rs) and [the Spider evaluation](docs/decisions/0005-bounded-pagination.md). Network transports for this experiment are confined to the test harness; the CLI accepts no arbitrary destinations.
