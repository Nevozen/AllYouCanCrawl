# P24: Validated web extraction, 2026-12-20

On this small, repeated HTML menu, selecting known fields with CSS took **18.61% less wall time** than detecting rows and projecting the same fields. Median CPU time fell 18.14% and peak working set rose 0.70%. CSS and XPath timings overlapped. For JSON, the three time ranges overlapped; the prompt path had the lowest median, not a guaranteed advantage. These are comparisons of existing methods, not a crawler-wide speedup or a change to the default method.

## Workload

The [worker](../../../crates/aycc-sources/benches/web.rs) runs `web::replay` on a synthetic menu with `https://store.example/menu/` as URL context. Compare methods **only within one input**. All enable schema reporting. Each replay checks the two complete ordered records against independent constants: Kopi Susu (18000), then Teh Melati (12000). It also checks the field types and counts, no missing or null cells, one imported page, URL, media type, byte count, no capture or revalidation time, no rendering, no refresh, no truncated discovery and zero requests. Any mismatch aborts the sample.

| Phase | Input and SHA-256 | Methods |
| --- | --- | --- |
| HTML | [721 bytes](../../../tests/fixtures/web/shop.html), `8baacbb536b601e0ff40af497e683a8bc7de8d94867e5a9608c16ff93d80684b` | CSS `.product` with `.name` and `.price`; XPath `//article` with `.//h2` and `.//span`; detected rows with named fields (`infer`); detected rows with a local prompt. Prices are strings. |
| JSON | [234 bytes](../../../tests/fixtures/web/menu.json), `da677af615b3620e7632b5e7c3f5f0acd2fed8a61978da2fa97e78fb3405e39f` | Explicit `/data/items` (`pointer`) or detected array (`infer`), both with `name,price=/offer/price`; detected array with a local prompt. Prices are integers. |

Both prompts are `Ambil nama produk dan harga`. Request construction, including translating the prompt or compiling selectors, is measured separately as `setup_s`. No model is involved. One untimed warm-up precedes each timed batch. The timer includes parsing the original bytes again, extraction, schema inspection and assertions. It excludes startup, input file reads, export and the controller. This is warm repeated extraction, not a cold-start or live-site benchmark.

## Results

[Raw 200000-replay measurements](web-200k.csv) at `4976dc5ec5a5b55c6eb5f19f5f1b19859d2c17a9`. Each cell shows the median [minimum, maximum] of eight independent single-worker processes. The method order within each phase reverses on even samples. The largest relative median absolute deviation (MAD) of any gated metric was 2.17%, below the [5% calibration limit](../../BENCHMARKS.md#regression-checks).

| Phase | Method | Elapsed s | CPU s | Peak bytes | Setup us |
| --- | --- | --- | --- | --- | --- |
| HTML | css | 4.9169 [4.7900, 5.1247] | 4.4766 [4.3750, 4.6719] | 5615616 [5615616, 5677056] | 92.0 [87.7, 155.2] |
| HTML | xpath | 4.9858 [4.8200, 5.2589] | 4.5156 [4.3438, 4.6719] | 5718016 [5713920, 5742592] | 106.7 [104.2, 123.7] |
| HTML | infer | 6.0412 [5.8396, 6.8299] | 5.4688 [5.2969, 5.6250] | 5576704 [5570560, 5591040] | 71.3 [70.5, 144.7] |
| HTML | prompt | 5.8629 [5.6912, 5.9560] | 5.4375 [5.2500, 5.5781] | 5584896 [5578752, 5591040] | 78.3 [75.4, 144.5] |
| JSON | pointer | 1.2128 [1.1626, 1.2944] | 1.1250 [1.0938, 1.1875] | 5009408 [5005312, 5013504] | 69.6 [67.7, 80.8] |
| JSON | infer | 1.1537 [1.1490, 1.2854] | 1.0938 [1.0625, 1.1875] | 5017600 [5013504, 5021696] | 69.3 [67.1, 116.0] |
| JSON | prompt | 1.1218 [1.0989, 1.1924] | 1.0312 [1.0000, 1.0781] | 5013504 [5009408, 5013504] | 76.6 [75.1, 91.2] |

Each sample validated 400000 records and decoded 144200000 HTML bytes or 46800000 JSON bytes. Across 56 samples that is 22400000 records from repeated inputs, not distinct products. Requests, errors, wire bytes in both directions, downloaded bodies, retained and persisted bytes were all zero. Ratios for zero baselines are undefined. The CSV files written by the controller are not crawler storage.

## Short calibration

The [first 56 samples](web-50k.csv) at `87fcf9c9e68abd086daa7cc2b7a56200560bdfbd` passed all record checks but were **inconclusive** for timing (exit 2). With 50000 replays per sample, JSON `infer` CPU time had a median of 0.265625 s and MAD of 0.015625 s (5.88%). All measured CPU times were multiples of 0.015625 s. One such step already exceeded the noise budget. Increasing the batch to 200000 lowered that relative MAD to 0.71% without changing the threshold, fixtures or extractor. Do not pool the two sets or compare their absolute timings.

## Reproduce

Windows 11 build 10.0.26300, Intel Core i5-12450H (8 cores, 12 logical CPUs), 15.7 GiB RAM, AC power, worker pinned to logical CPU 5. Rust 1.100.1 (`20ddd0171`, x86_64-pc-windows-msvc), Cargo 1.100.1 release defaults, Python 3.11.9, psutil 7.2.1. The controller measures the worker's user plus system CPU delta and Windows lifetime peak working set, including setup and all threads. No worker subprocesses. Each replay uses the default one-page, 4 MiB, 30-second limits.

Run from the repository root using new output paths. Use the matching revision for each command; the current driver uses 200000 replays. Substitute an available logical CPU on your machine.

```sh
cargo fetch --locked
python -m pip install psutil==7.2.1
cargo test --frozen -p aycc-sources --bench web
# 4976dc5 and the final P24 implementation
python tools/bench/run.py --scenario web --samples 8 --cpus 5 --calibrate --out web-200k.csv
# Only at 87fcf9c, the initial short trial
python tools/bench/run.py --scenario web --samples 8 --cpus 5 --calibrate --out web-50k.csv
```

The local machine is not a fixed-frequency lab. Use a new calibration for your own runner. The default offline CI exercises all seven extractions once and tests rejection of incompatible inputs and counters; it never gates a PR on shared-runner timings.
