"""Measure the release catalog benchmark on loopback. Requires psutil."""

import argparse
import csv
import hashlib
import json
from pathlib import Path
from statistics import median
import subprocess
import sys

import psutil

ROOT = Path(__file__).resolve().parents[2]


def build():
    command = ["cargo", "build", "--frozen", "--release", "--bench", "catalog",
               "-p", "aycc-sources", "--message-format=json-render-diagnostics"]
    result = subprocess.run(command, cwd=ROOT, text=True, encoding="utf-8",
                            stdout=subprocess.PIPE, check=True)
    for line in result.stdout.splitlines():
        item = json.loads(line)
        if item.get("target", {}).get("name") == "catalog" and item.get("executable"):
            return item["executable"]
    raise RuntimeError("Cargo did not produce a catalog benchmark")


def corpus(pages, change_percent=0):
    digest = hashlib.sha256()
    size = changed_bytes = changed = 0
    for page in range(pages):
        update = page % 100 < change_percent
        item = {"id": page, "quantity": (page * 7 + 3) % 101 + int(update)}
        links = [page + 1] if page < pages - 1 else []
        body = json.dumps({"items": [item], "next": links}, separators=(",", ":")).encode()
        digest.update(body)
        size += len(body)
        if update:
            changed += 1
            changed_bytes += len(body)
    return digest.hexdigest(), size, changed, changed_bytes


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


def measure(binary, method, phase, pages, cpus):
    args = [binary, "--measure", method, phase, str(pages)]
    with subprocess.Popen(args, stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True) as child:
        try:
            process = psutil.Process(child.pid)
            if cpus:
                process.cpu_affinity(cpus)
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


def collect(binary, samples, pages, cpus, scenario):
    rows = []
    if scenario == "refresh":
        methods = ("full", "conditional")
        phases = {f"refresh-{rate}": corpus(pages, rate) for rate in (0, 1, 10, 100)}
    else:
        methods = ("spider", "minimal")
        phases = dict.fromkeys(("cold", "warm"), corpus(pages))
    for sample in range(1, samples + 1):
        for phase, (digest, size, changed, changed_bytes) in phases.items():
            for method in methods if sample % 2 else reversed(methods):
                metrics = measure(binary, method, phase, pages, cpus)
                expected_hits = pages - changed if method == "conditional" else 0
                expected_bytes = changed_bytes if method == "conditional" else size
                if (metrics["records"] != pages or metrics["requests"] != pages
                        or metrics["errors"] or metrics["decoded_bytes"] != size
                        or metrics["not_modified"] != expected_hits
                        or metrics["body_bytes"] != expected_bytes):
                    raise RuntimeError("invalid catalog result; no timing accepted")
                rows.append({"sample": sample, "method": method, "phase": phase,
                             "corpus_sha256": digest, **metrics})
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
    parser.add_argument("--scenario", choices=["static", "refresh"], default="static")
    parser.add_argument("--samples", type=int, default=5)
    parser.add_argument("--pages", type=int, default=10_000)
    parser.add_argument("--cpus", type=int, nargs="+", help="logical CPU IDs for the worker")
    args = parser.parse_args()
    if args.samples < 1 or not 1 <= args.pages <= 10_000:
        parser.error("expected at least one sample and 1..10000 pages")
    if args.out.exists() or not args.out.parent.is_dir():
        parser.error("choose a new CSV path in an existing directory")
    rows = collect(build(), args.samples, args.pages, args.cpus, args.scenario)
    with args.out.open("x", encoding="utf-8", newline="") as out:
        writer = csv.DictWriter(out, fieldnames=list(rows[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)
    summarize(rows)


if __name__ == "__main__":
    main()
