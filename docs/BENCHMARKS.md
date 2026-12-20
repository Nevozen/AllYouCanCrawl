# Performance protocol

The stretch targets are 100× less elapsed time and 99.9% less CPU time, peak RAM, persistent storage and transferred bytes. Report each independently. A 99.9% reduction leaves one thousandth of the original resource use. These are goals, not measured project-wide results.

## Published runs

- [P07: Minimal HTTP vs. Spider](bench/p07-catalog/README.md) on the same 10,000 loopback pages, cold and warm. Includes the raw measurements and reproduction instructions.
- [P08: Conditional refresh vs. full fetch](bench/p08-refresh/README.md) at 0%, 1%, 10% and 100% changes. Fewer body bytes did not guarantee fewer HTTP bytes or lower latency.

## Baselines

Compare the same job and output semantics. Use RAE as the reference for setup and time to a first valid typed result on an authorized example. Measure repeat runs with an existing client separately. Use Spider and minimal Rust HTTP for throughput. Use a browser baseline only where equivalent content is produced. Record every revision, build mode and configuration.

## Workloads

| Scenario | Fixed conditions | Acceptance |
| --- | --- | --- |
| Jeddah replay | Local provider fixture and fixed clock | Seven dates, 21 values, provenance and explicit errors |
| Static crawl | Local corpus, 10,000 pages, bounded depth | Same distinct records and fields |
| Rendered pages | Local scripted pages with known output | Same records, include child processes |
| Recrawl | 0%, 1%, 10% and 100% changes | No missed changes or stale output |
| Recovery | Inject disconnects, 429 and malformed inputs locally | Respect retry limits, no duplicates or silent loss |

Use real workload shapes collected with permission and sanitized for replay. Hold hardware, concurrency, network conditions and resource caps constant. Use release builds. Separate cold and warm cache. Alternate baseline and candidate. Start with at least five measured runs each. Publish sample count, median, spread and raw results. Report p95 only with enough events.

## Measurement and decisions

Record elapsed time, total process-tree user + system CPU seconds, peak process-tree memory with its measurement method, bytes persisted including caches, bytes sent and received, requests, valid records and errors. Use baseline / candidate for speedup and 100 × (1 − candidate / baseline) for reduction. Mark undefined ratios or unavailable counters explicitly.

Save sanitized results under docs/bench/<run-id>/ with exact reproduction commands, hardware, OS, compiler, commit IDs, corpus digest and limitations. Reject gains that lose data, reduce freshness or shift work outside the measured process.

Profile first, change one bottleneck per PR and remeasure. Investigate repeat regressions over 5% beyond measured noise. Use a controlled runner for performance gates. Treat two consecutive experiments below 2% or within noise as a reason to stop and document the next constraint. These are initial project thresholds and can be recalibrated with evidence.
