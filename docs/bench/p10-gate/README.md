# P10: Calibrating regression checks, 2026-12-20

**Offline replay passed the same-revision control.** Its median elapsed time differed by +0.28%. **Catalog timings were inconclusive** on this host. Do not use the HTTP measurements as a calibrated baseline. The [gate](../../BENCHMARKS.md#regression-checks) rejects those sets instead of attributing machine noise to code changes.

## Replay control

[Calibration CSV](replay.csv) and [control CSV](replay-control.csv) at `3b655f7b03ca9077ccb96ebd21c9ad56bd02b097`. Nine independent worker processes per set. Each performed one untimed warm-up and 500000 timed replays, validating all seven local dates, 21 values, station, source mode, zone and capture time against the [historical oracle](../../../tests/fixtures/jeddah/expected.csv) and fixed metadata. The timed work includes decoding and assertions, not process startup or CSV preparation. No outbound traffic, requests, persisted bytes or errors. Each sample decoded 269000000 bytes and checked 3500000 records. Input SHA-256: `f45247d8b0d06e2c77214c9b4ea72adff9fab06c5c7efe2c11d5c98dcc8ddb97`.

| Metric | Calibration median [min, max] | Sample variance | MAD | Upper limit | Control median [min, max] |
| --- | --- | ---: | ---: | ---: | --- |
| Wall s | 1.7332 [1.7051, 2.0717] | 0.013507 | 0.02173 | 1.8851 | 1.7380 [1.7146, 1.7848] |
| CPU s | 1.5469 [1.4531, 1.7969] | 0.009711 | 0.03125 | 1.7180 | 1.5469 [1.4531, 1.5781] |
| Peak bytes | 4599808 [4595712, 4743168] | 2.306e9 | 0 | 4829798.4 | 4599808 [4595712, 4603904] |

Variance is in squared units. The wall-time MAD was 1.25% of the median during calibration and 0.66% on control. CPU MAD was 2.02% for both. Network and persistence counters were consistently zero, so relative reductions are undefined. No optimization is claimed.

## Reproduce

Windows 11 Home 10.0.26300, Intel i5-12450H (8 cores, 12 logical CPUs), 15.7 GiB RAM, AC power, worker pinned to logical CPU 5. Rust 1.100.1 (20ddd0171, x86_64-pc-windows-msvc), Cargo 1.100.1 release defaults, Python 3.11.9, psutil 7.2.1. The controller reads user + system CPU deltas and the Windows lifetime peak working set of the worker, including its threads. No worker subprocesses. This is a local machine, not an exclusive or fixed-frequency lab.

```sh
cargo fetch --locked
python -m pip install psutil==7.2.1
python tools/bench/run.py --calibrate --out replay.csv --samples 9 --scenario replay --cpus 5
python tools/bench/run.py --baseline replay.csv --out replay-control.csv --samples 9 --scenario replay --cpus 5
```

Use new output paths and a logical CPU available on your machine. Compare only on the same hardware. A different compiler or runner configuration requires new calibration.

## Rejected HTTP calibrations

First attempt at `fcdda6d3823fa40a7122061cc843c84c0eab8b5e`: [calibration](calibration.csv), [same-build control](control.csv), [automatic rerun](control-rerun.csv). Each set has nine trials per method and phase on the [P07 corpus](../p07-catalog/README.md) with the same adapter versions and caps. Warm Spider elapsed medians were 0.5874, 0.8091 and 0.7732 seconds. Both controls exceeded the 0.7310 s limit despite identical code. The calibration's relative MAD reached 15.15% for CPU and 6.91% for elapsed time. Seven groups exceeded the 5% stability criterion. The original checker reported a false positive.

The [single-CPU experiment](single.csv) at `68861a9f1dfa00bb231f4008de7304a636202d20` kept both server and client on logical CPU 5. Five groups still exceeded the stability limit, including warm Spider CPU (10.71% MAD). The revised checker stopped with exit 2; the previous calibration also now fails closed. All 144 HTTP samples passed record and count checks. This data supports separating correctness from timing on shared runners. A quiet dedicated runner is needed for reliable catalog performance comparisons.

```sh
# First two commands at fcdda6d; the final checker will reject that noisy baseline.
python tools/bench/run.py --calibrate --out calibration.csv --samples 9 --pages 10000 --cpus 3 5
python tools/bench/run.py --baseline calibration.csv --out control.csv --samples 9 --pages 10000 --cpus 3 5
# Single-CPU experiment at 68861a9
python tools/bench/run.py --calibrate --out single.csv --samples 9 --pages 10000 --cpus 5
```

The [offline tests](../../../tools/ci/test_regression.py) cover corrupt data, incomplete groups, skipped changes, resource counters, stable repeated regressions, transient signals and unstable controls. They do not compare a GitHub runner's speed against these numbers.
