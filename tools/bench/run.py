"""Measure release workloads on loopback or offline. Requires psutil."""

import argparse
import csv
import hashlib
import json
from pathlib import Path
import platform
from statistics import median
import subprocess
import sys

import psutil

if __package__:
    from . import regression
else:
    import regression

ROOT = Path(__file__).resolve().parents[2]


def build(bench):
    command = ["cargo", "build", "--frozen", "--release", "--bench", bench,
               "-p", "aycc-sources", "--message-format=json-render-diagnostics"]
    result = subprocess.run(command, cwd=ROOT, text=True, encoding="utf-8",
                            stdout=subprocess.PIPE, check=True)
    for line in result.stdout.splitlines():
        item = json.loads(line)
        if item.get("target", {}).get("name") == bench and item.get("executable"):
            return item["executable"]
    raise RuntimeError("Cargo did not produce a benchmark worker")


def runner_id(cpus):
    battery = psutil.sensors_battery()
    if battery and not battery.power_plugged:
        raise ValueError("controlled comparisons require AC power")
    if not cpus or not set(cpus) <= set(psutil.Process().cpu_affinity()):
        raise ValueError("specify available logical CPU IDs with --cpus")
    config = (platform.system(), platform.version(), platform.machine(), platform.processor(),
              psutil.cpu_count(), psutil.cpu_count(logical=False), sorted(cpus),
              round(psutil.virtual_memory().total / 2**30, 1), platform.python_version(),
              psutil.__version__, subprocess.check_output(["rustc", "-Vv"], text=True))
    return hashlib.sha256(json.dumps(config).encode()).hexdigest()


def cpu(process):
    times = process.cpu_times()
    return times.user + times.system


def peak_bytes(process):
    if sys.platform == "win32":
        return process.memory_info().peak_wset
    if sys.platform.startswith("linux"):
        for line in Path(f"/proc/{process.pid}/status").read_text().splitlines():
            if line.startswith("VmHWM:"):
                return int(line.split()[1]) * 1024
    return None


def measure(binary, method, phase, units, cpus):
    args = [binary, "--measure", method, phase, str(units)]
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as child:
        try:
            process = psutil.Process(child.pid)
            if cpus:
                process.cpu_affinity(cpus)
                if set(process.cpu_affinity()) != set(cpus):
                    raise RuntimeError("unexpected worker CPU affinity")
            print("start", file=child.stdin, flush=True)
            if child.stdout.readline().strip() != "ready":
                raise RuntimeError("benchmark setup failed")
            before = cpu(process)
            print("go", file=child.stdin, flush=True)
            line = child.stdout.readline()
            if not line:
                raise RuntimeError("benchmark failed before returning a sample")
            elapsed_cpu = cpu(process) - before
            peak = peak_bytes(process)
            if process.children(recursive=True):
                raise RuntimeError("unmeasured child processes")
            print("done", file=child.stdin, flush=True)
            if child.wait(timeout=10):
                raise RuntimeError("benchmark exited unsuccessfully")
        finally:
            if child.poll() is None:
                child.kill()
    return {**json.loads(line), "cpu_s": elapsed_cpu, "peak_bytes": peak}


def collect(binary, samples, units, cpus, expected):
    rows = []
    phases = {}
    for phase, method in expected:
        phases.setdefault(phase, []).append(method)
    for sample in range(1, samples + 1):
        for phase, methods in phases.items():
            for method in methods if sample % 2 else reversed(methods):
                metrics = measure(binary, method, phase, units, cpus)
                reference = expected[phase, method]
                row = {"sample": sample, "method": method, "phase": phase,
                       "corpus_sha256": reference["corpus_sha256"], **metrics}
                regression.check_output(row, reference)
                rows.append(row)
                print(f"{sample} {method} {phase} {metrics['elapsed_s']:.6f}s", file=sys.stderr)
    return rows


def summarize(rows):
    for phase, method in sorted({(row["phase"], row["method"]) for row in rows}):
        group = [row for row in rows if (row["phase"], row["method"]) == (phase, method)]
        print(phase, method, "n =", len(group))
        for name in ("elapsed_s", "setup_s", "cpu_s", "peak_bytes", "sent_bytes",
                     "received_bytes", "persisted_bytes"):
            values = [row[name] for row in group if row[name] is not None]
            if values:
                print(f"  {name}: {median(values):.8g} [{min(values):.8g}, {max(values):.8g}]")
            else:
                print(f"  {name}: unavailable")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--scenario", choices=["static", "refresh", "replay", "web"], default="static")
    parser.add_argument("--samples", type=int, default=5)
    parser.add_argument("--pages", type=int, default=10_000)
    parser.add_argument("--cpus", type=int, nargs="+", help="logical CPU IDs for the worker")
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--calibrate", action="store_true", help="record a pinned baseline")
    mode.add_argument("--baseline", type=Path, help="compare with a calibrated CSV; rerun on regression")
    args = parser.parse_args()
    if args.samples < 1 or not 1 <= args.pages <= 10_000:
        parser.error("expected at least one sample and 1..10000 pages")
    rerun = args.out.with_name(f"{args.out.stem}-rerun{args.out.suffix}")
    if args.out.exists() or not args.out.parent.is_dir() or (args.baseline and rerun.exists()):
        parser.error("choose a new CSV path in an existing directory")
    controlled = args.calibrate or args.baseline
    if controlled and (args.samples < 5 or args.pages != 10_000):
        parser.error("controlled runs require at least five samples and 10000 pages")
    if args.scenario in ("web", "replay") and args.pages != 10_000:
        parser.error("--pages applies only to HTTP jobs")
    # At 50k web replays one Windows CPU accounting tick exceeded the 5% noise budget.
    units = {"web": 200_000, "replay": 500_000}.get(args.scenario, args.pages)
    expected = regression.workloads(args.scenario, units)
    runner = runner_id(args.cpus) if controlled else None
    if args.baseline:
        with args.baseline.open(encoding="utf-8", newline="") as source:
            baseline = regression.series(csv.DictReader(source), expected, args.samples, runner)
    binary = build(args.scenario if args.scenario in ("web", "replay") else "catalog")

    def measure_set(attempt):
        rows = collect(binary, args.samples, units, args.cpus, expected)
        if controlled:
            if runner != runner_id(args.cpus):
                raise ValueError("runner changed during measurement")
            for row in rows:
                row["runner"] = runner
            groups = regression.series(rows, expected, args.samples, runner)
        path = args.out if attempt == 1 else rerun
        with path.open("x", encoding="utf-8", newline="") as out:
            writer = csv.DictWriter(out, fieldnames=list(rows[0]), lineterminator="\n")
            writer.writeheader()
            writer.writerows(rows)
        summarize(rows)
        return groups if controlled else None

    if args.baseline:
        status, reason = regression.check(baseline, measure_set)
        print(reason)
        return status
    groups = measure_set(1)
    if args.calibrate:
        for key, center, spread, mad, limit in regression.limits(groups):
            print(*key, f"median={center:.8g} variance={spread:.8g} MAD={mad:.8g} limit={limit:.8g}")
        if noise := regression.unstable(groups):
            print("inconclusive: unstable calibration:", noise)
            return 2
    return 0


if __name__ == "__main__":
    try:
        sys.exit(main())
    except (ValueError, RuntimeError, OSError, subprocess.CalledProcessError) as error:
        sys.exit(f"measurement rejected: {error}")
