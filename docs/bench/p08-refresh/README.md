# P08: Conditional catalog refresh, 2026-12-20

Conditional requests reduced **total HTTP bytes** by 30.82%, 30.40% and 26.64% at 0%, 1% and 10% changes. At 100% they **added 10.99%**. Request count did not fall. Peak working set rose about 22% in every group. Wall-time ranges overlap substantially; do not conclude that revalidation is faster. Keep caching opt-in.

[Raw CSV](raw.csv), five measured runs per cell, median [min, max]. HTTP bytes include the request, response and headers. Deterministic counts and sizes were identical across the five runs in each cell.

| Changed | Fetch | 304s | Body bytes | HTTP bytes | Wall seconds | CPU seconds | Peak working set (bytes) |
| --- | --- | ---: | ---: | ---: | --- | --- | --- |
| 0% | Full | 0 | 506887 | 2264667 | 3.911 [1.892, 4.122] | 2.219 [2.063, 2.953] | 8785920 [8769536, 12357632] |
| 0% | Conditional | 10000 | 0 | 1566670 | 2.501 [1.766, 4.901] | 2.188 [1.594, 3.500] | 10739712 [10719232, 10817536] |
| 1% | Full | 0 | 506889 | 2264669 | 2.200 [1.824, 4.578] | 2.266 [1.781, 3.047] | 8798208 [8777728, 8806400] |
| 1% | Conditional | 9900 | 5069 | 1576139 | 3.122 [1.850, 4.028] | 2.078 [1.828, 2.938] | 10756096 [10723328, 10797056] |
| 10% | Full | 0 | 506907 | 2264687 | 3.287 [1.763, 3.919] | 1.984 [1.516, 2.328] | 8806400 [8790016, 8826880] |
| 10% | Conditional | 9000 | 50691 | 1661361 | 2.536 [1.972, 3.309] | 1.672 [1.547, 2.359] | 10772480 [10694656, 10792960] |
| 100% | Full | 0 | 507085 | 2264865 | 2.209 [1.738, 2.796] | 1.891 [1.563, 2.172] | 8781824 [8765440, 8802304] |
| 100% | Conditional | 0 | 507085 | 2513755 | 2.164 [1.776, 3.115] | 1.984 [1.828, 2.234] | 10739712 [10694656, 10797056] |

## Reproduce

Measured revision `5fbdea4285cc19239ff67b5947f663ee53b978eb`, base `93a1d86567d91625c09eebdda258c9ccaa6ab864`. Same [machine, build settings, process counters and limits as P07](../p07-catalog/README.md): i5-12450H, 15.7 GiB, Windows 11 10.0.26300 on AC, logical CPUs 2 and 4, Rust 1.100.1 release, Python 3.11.9. From the root with a new output path:

```sh
cargo fetch --locked
python -m pip install psutil==7.2.1
python tools/bench/run.py --scenario refresh --out refresh.csv --samples 5 --pages 10000 --cpus 2 4
```

Each worker primes the same ureq 3.6.0 connection with a full traversal, then changes quantity by one where `id % 100 < rate`. Both arms serve ETags; only the conditional arm sends `If-None-Match`. Order alternates between samples. The timed interval excludes priming but includes HTTP, decoding and checking all 10000 records; peak memory includes priming. The [2 MiB cache](../../decisions/0006-conditional-refresh.md) retained 585777 to 585975 bytes of bodies and tags, plus index and allocation overhead. Nothing persisted in either arm.

All 40 samples produced exactly 10000 requests, 10000 correct records and zero errors. For each rate the CSV identifies the final reference corpus by SHA-256. The controller independently checks payload, decoded size and 304 counts. The worker rejects any stale quantity, missing or duplicate ID. Separate tests reject invalid or unsolicited 304s, wrong source reuse, oversize entries, rate limits and malformed updates. These results assume reliable validators, not a real provider. Variable host load limits timing comparisons.
