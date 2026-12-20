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

## Adaptive execution

Use `aycc_engine::adaptive::execute` with a job, a list of permitted or excluded methods, the initial page, depth cap and expected number of distinct records. Each method identifies the same source and mode, an authorized transport and an estimated total cost in one caller-defined unit. Lower cost wins; ties keep input order. Cost is a ranking, not a promise of elapsed time. Caller policy, not page content, supplies these settings.

All attempts use the same schema, start time and resource accounting. A malformed page, invalid field, conflicting record or wrong count allows another eligible method. No attempt contributes partial rows to the next. HTTP errors (including denial and throttling), transport failures and limits stop the job. A live job cannot select a fixture.

`Selection` gives the original method index, validated batch with aggregate usage and ordered rejection reasons. `NoMatch` carries the reasons and usage without a batch. Use the indices to look up caller-owned method names; diagnostics contain no response bodies or destinations. See [policy and failure examples](crates/aycc-sources/tests/adaptive.rs) and [the two-adapter loopback case](crates/aycc-sources/tests/pagination.rs).
