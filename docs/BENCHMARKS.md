# Performance protocol

The stretch targets are 100× less elapsed time and 99.9% less CPU time, peak RAM, persistent storage and transferred bytes. Report each independently. A 99.9% reduction leaves one thousandth of the original resource use. These are goals, not measured project-wide results.

## Published runs

- [P07: Minimal HTTP vs. Spider](bench/p07-catalog/README.md) on the same 10,000 loopback pages, cold and warm. Includes the raw measurements and reproduction instructions.
- [P08: Conditional refresh vs. full fetch](bench/p08-refresh/README.md) at 0%, 1%, 10% and 100% changes. Fewer body bytes did not guarantee fewer HTTP bytes or lower latency.
- [P10: Regression calibration and same-revision controls](bench/p10-gate/README.md). Offline replay was stable on the measured configuration; loopback timing was not.
- [P24: Offline web extraction](bench/p24-web/README.md). Compare CSS, XPath, row detection and local prompts on one HTML input, and JSON Pointer, array detection and prompts on a separate JSON input.

## Baselines

Compare the same job and output semantics. Use RAE as the reference for setup and time to a first valid typed result on an authorized example. Measure repeat runs with an existing client separately. Use Spider and minimal Rust HTTP for throughput. Use a browser baseline only where equivalent content is produced. Record every revision, build mode and configuration.

## Workloads

| Scenario | Fixed conditions | Acceptance |
| --- | --- | --- |
| Jeddah replay | Local provider fixture and fixed clock | Seven dates, 21 values, provenance and explicit errors |
| Web replay | Same fixture and projected fields within each media type | Two ordered products, exact types, schema and imported provenance; no network or cache |
| Static crawl | Local corpus, 10,000 pages, bounded depth | Same distinct records and fields |
| Rendered pages | Local scripted pages with known output | Same records, include child processes |
| Recrawl | 0%, 1%, 10% and 100% changes | No missed changes or stale output |
| Recovery | Inject disconnects, 429 and malformed inputs locally | Respect retry limits, no duplicates or silent loss |

Use real workload shapes collected with permission and sanitized for replay. Hold hardware, concurrency, network conditions and resource caps constant. Use release builds. Separate cold and warm cache. Alternate baseline and candidate. Start with at least five measured runs each. Publish sample count, median, spread and raw results. Report p95 only with enough events.

## Measurement and decisions

Record elapsed time, total process-tree user + system CPU seconds, peak process-tree memory with its measurement method, bytes persisted including caches, bytes sent and received, requests, valid records and errors. Use baseline / candidate for speedup and 100 × (1 − candidate / baseline) for reduction. Mark undefined ratios or unavailable counters explicitly.

Save sanitized results under docs/bench/<run-id>/ with exact reproduction commands, hardware, OS, compiler, commit IDs, corpus digest and limitations. Reject gains that lose data, reduce freshness or shift work outside the measured process.

Profile first, change one bottleneck per PR and remeasure. Investigate repeat regressions over 5% beyond measured noise. Use a controlled runner for performance gates. Treat two consecutive experiments below 2% or within noise as a reason to stop and document the next constraint. These are initial project thresholds and can be recalibrated with evidence.

## Regression checks

Use the same quiet, AC-powered Windows or Linux runner for calibration and comparison. Prepare the locked dependencies and Python `psutil` (tested with 7.2.1). Pick available logical CPUs for the worker, use new paths for results and record both Git revisions. A shared, variable-load CI VM is not a timing reference.

```sh
cargo fetch --locked
python tools/bench/run.py --calibrate --out baseline.csv --scenario replay --samples 9 --cpus 5
# Run on the candidate revision with the same options.
python tools/bench/run.py --baseline baseline.csv --out candidate.csv --scenario replay --samples 9 --cpus 5
```

Choose the same scenario for both commands. `replay` runs 500000 offline Jeddah forecasts per sample. `web` runs 200000 offline menu extractions per sample for each of seven method and input pairs. `static` (default) measures the cold and warm catalog, and `refresh` measures four update rates. Controlled HTTP runs require 10000 pages. Use at least five samples per method and phase. The runner checks affinity and AC status where reported. It compares a configuration digest covering platform, processor description, core counts, affinity, RAM, Python, psutil and compiler. This catches configuration drift, not all load or hardware differences. Do not reuse the checked-in timings as a portable threshold.

The [gate](../tools/bench/regression.py) validates workload identity, complete sample groups, reference digest, counts, errors, body and decoded bytes, 304 counts and finite counters before comparing medians. The Rust worker also verifies every record. Incorrect or incomparable samples fail immediately. A timing retry cannot turn bad data into a pass.

Each method and phase gets separate limits for elapsed time, CPU, peak working set, bytes sent, bytes received and bytes persisted. Calibration prints sample variance and median absolute deviation (MAD). The upper limit is `1.05 * baseline_median + 3 * MAD` in the metric's own units, including zero for a consistently zero counter. This is a noise allowance, not a confidence interval. Inspect spread before adopting a baseline: wide noise bands can hide small regressions.

If any MAD exceeds 5% of its median, the series is too noisy to identify regressions reliably. An unstable calibration exits 2 and cannot be used as a baseline. If a candidate is noisy or exceeds any limit, the tool repeats the entire comparison once and writes a separate `candidate-rerun.csv`. A repeated violation in the same metric, method and phase on two stable sets fails (exit 1). Unstable reruns, signals after a noisy first set or only new signals are inconclusive (exit 2). A clean rerun reports the transient signal. Preserve all samples and investigate before changing the baseline.

`python tools/dev/verify.py` runs small catalog, forecast and web replay correctness checks and deterministic gate tests offline, not hardware-dependent timing thresholds. No `psutil` installation is needed for CI.
