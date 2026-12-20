# P07: Catalog baseline, 2026-12-20

At 10,000 local pages, Spider was faster on this host but used more memory and sent more HTTP bytes. These are single-threaded-client loopback results, not a general web crawling comparison. [Raw CSV](raw.csv), five measured samples per cell. Median [min, max]; no tail percentiles.

| Phase | HTTP adapter | Wall seconds | CPU seconds | Peak working set (bytes) |
| --- | --- | --- | --- | --- |
| Cold | Minimal | 2.098 [1.944, 2.195] | 2.188 [1.797, 2.250] | 8749056 [8724480, 8777728] |
| Cold | Spider | 0.837 [0.751, 0.879] | 0.828 [0.609, 0.875] | 9535488 [9510912, 12337152] |
| Warm | Minimal | 2.045 [1.954, 2.196] | 2.172 [1.844, 2.281] | 8785920 [8753152, 8806400] |
| Warm | Spider | 0.772 [0.560, 0.870] | 0.672 [0.453, 0.844] | 9572352 [9535488, 9584640] |

Taking minimal HTTP as the baseline, median elapsed speedups were 2.51x cold and 2.65x warm. CPU fell 62.1% and 69.1%. Median peak memory rose about 9% in both cases. Each minimal run sent 868890 bytes; Spider sent 1018890. Each received 1236887 bytes, including 506887 body bytes. Total HTTP bytes rose 7.12%. Neither path persisted data (storage ratio undefined). Each measured run validated 10000 sorted IDs and quantities with 10000 requests and zero errors.

## Reproduce

Measured revision `ffa39e77bbf12d7e80cc5b944c57bfbc3b77c8d8` based on `59dc0473cb6e601caf9510fb5edf91a61939f28d`. Use the P07 revision for an exact harness match. From the workspace root with an empty output path:

```sh
cargo fetch --locked
python -m pip install psutil==7.2.1
python tools/bench/run.py --out catalog.csv --samples 5 --pages 10000 --cpus 2 4
```

Windows 11 Home 10.0.26300, i5-12450H (8 cores / 12 threads), 15.7 GiB RAM, AC power, worker affinity logical CPUs 2 and 4. Rust 1.100.1 (20ddd0171, x86_64-pc-windows-msvc), Cargo 1.100.1, release defaults, Python 3.11.9, [psutil](https://pypi.org/project/psutil/7.2.1/) 7.2.1 (BSD-3-Clause, measurement only). Omit or adjust `--cpus` where necessary and record the change. See [adapter versions and limitations](../../decisions/0005-bounded-pagination.md); minimal is ureq 3.6.0, Spider 2.37.27 uses reqwest 0.12.28.

## Method and limits

- The [worker](../../../crates/aycc-sources/benches/catalog.rs) serves generated JSON over persistent IPv4 loopback HTTP, one item per page, IDs 0..9999, quantity `(7 * id + 3) % 101`, next ID until the last page. Depth 9999, concurrency one, 10000 requests, 16 MiB, 120 s. The independent [controller](../../../tools/bench/run.py) reconstructs the reference corpus (SHA-256 of concatenated bodies in ID order: `9bf128ca96aacff8df0428b50143858a3072adf5bf3354c93956270baae441d4`) and checks the body size. The worker checks every value and the server request count before reporting.
- Each trial gets a new process. Adapter order reverses on alternate samples. Cold includes client and server setup (median 3.64 ms minimal, 2.79 ms Spider); warm reuses both after one full untimed traversal. Neither caches content. This is not an OS disk-cache flush. Wall time includes record validation, not compilation, process launch or teardown.
- CPU is the worker's user + system time delta, including the server thread. Peak is Windows `peak_wset` over that process lifetime, including warm-up. No worker subprocesses. Python controls the run outside the measured job. Sent and received are HTTP message bytes at the server, including headers, not TCP overhead. Persistent bytes exclude the controller's results CSV.
- Setup was small relative to traversal. With tiny bodies, HTTP headers dominate transferred bytes. Test conditional refresh separately before assuming smaller response bodies help. Host load and frequency were not isolated. This is not a regression gate.
- No browser or generation comparison: [RAE at 562e11e](https://github.com/kalil0321/reverse-api-engineer/tree/562e11efdb6d468d4d105b661ffe4ef4332bae2b) uses a capture and generation workflow. Its setup and time to first result are not interchangeable with repeated typed fetches. No RAE, rendered-page or provider timing is claimed.
