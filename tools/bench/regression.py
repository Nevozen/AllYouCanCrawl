"""Offline correctness and noise gates shared by calibration and comparison."""

from collections import defaultdict
import hashlib
import json
import math
from pathlib import Path
from statistics import median, variance

METRICS = ("elapsed_s", "cpu_s", "peak_bytes", "sent_bytes", "received_bytes", "persisted_bytes")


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


def workloads(scenario, units):
    if scenario == "web":
        root = Path(__file__).resolve().parents[2] / "tests/fixtures/web"
        expected = {}
        for phase, filename, methods in [
            ("html", "shop.html", ("css", "xpath", "infer", "prompt")),
            ("json", "menu.json", ("pointer", "infer", "prompt")),
        ]:
            data = (root / filename).read_bytes()
            for method in methods:
                expected[phase, method] = {
                    "corpus_sha256": hashlib.sha256(data).hexdigest(), "records": 2 * units,
                    "requests": 0, "errors": 0, "decoded_bytes": len(data) * units,
                    "body_bytes": 0, "not_modified": 0, "sent_bytes": 0, "received_bytes": 0,
                    "persisted_bytes": 0, "retained_bytes": 0,
                }
        return expected
    if scenario == "replay":
        root = Path(__file__).resolve().parents[2]
        data = (root / "tests/fixtures/jeddah/basic-day.json").read_bytes()
        return {("offline", "fixture"): {
            "corpus_sha256": hashlib.sha256(data).hexdigest(), "records": 7 * units,
            "requests": 0, "errors": 0, "decoded_bytes": len(data) * units,
            "body_bytes": 0, "not_modified": 0, "sent_bytes": 0, "received_bytes": 0,
        }}
    pages = units
    if scenario == "refresh":
        methods = ("full", "conditional")
        phases = {f"refresh-{rate}": corpus(pages, rate) for rate in (0, 1, 10, 100)}
    elif scenario == "static":
        methods = ("spider", "minimal")
        phases = dict.fromkeys(("cold", "warm"), corpus(pages))
    else:
        raise ValueError("unknown workload")
    expected = {}
    for phase, (digest, size, changed, changed_bytes) in phases.items():
        for method in methods:
            expected[phase, method] = {
                "corpus_sha256": digest, "records": pages, "requests": pages, "errors": 0,
                "decoded_bytes": size, "not_modified": pages - changed if method == "conditional" else 0,
                "body_bytes": changed_bytes if method == "conditional" else size,
            }
    return expected


def check_output(row, reference):
    for field, value in reference.items():
        if str(row.get(field)) != str(value):
            raise ValueError(f"invalid {field}; no timing accepted")


def series(rows, expected, samples, runner):
    """Validate every sample, not just the ones near the median."""
    if samples < 5 or not runner or not expected:
        raise ValueError("need a controlled runner, workloads and at least five samples")
    pending = {(phase, method, str(i)) for phase, method in expected
               for i in range(1, samples + 1)}
    groups = defaultdict(list)
    for row in rows:
        phase, method = row.get("phase"), row.get("method")
        key = (phase, method, str(row.get("sample")))
        if key not in pending or row.get("runner") != runner:
            raise ValueError("unexpected runner, workload or duplicate sample")
        pending.remove(key)
        check_output(row, expected[phase, method])
        for metric in METRICS:
            try:
                value = float(row[metric])
            except (KeyError, TypeError, ValueError) as error:
                raise ValueError(f"missing or invalid {metric}") from error
            zero_allowed = metric == "persisted_bytes" or expected[phase, method].get(metric) == 0
            if not math.isfinite(value) or value < 0 or (value == 0 and not zero_allowed):
                raise ValueError(f"invalid {metric}")
            groups[phase, method, metric].append(value)
    if pending:
        raise ValueError("incomplete benchmark series")
    return dict(groups)


def limits(baseline):
    for key, values in baseline.items():
        center = median(values)
        mad = median(abs(value - center) for value in values)
        yield key, center, variance(values), mad, center * 1.05 + 3 * mad


def unstable(groups):
    """Reject typical jitter above the 5% effect we want to investigate."""
    return sorted(key for key, center, _, mad, _ in limits(groups) if mad > 0.05 * center)


def compare(baseline, candidate):
    if not baseline or candidate.keys() != baseline.keys():
        raise ValueError("different measurement groups")
    return {key: (median(candidate[key]), limit)
            for key, _, _, _, limit in limits(baseline)
            if median(candidate[key]) > limit}


def check(baseline, measure):
    """Only performance signals get a retry. A correctness failure propagates."""
    noise = unstable(baseline)
    if noise:
        return 2, f"inconclusive: unstable calibration: {noise}"
    initial = measure(1)
    first = compare(baseline, initial)
    noisy = unstable(initial)
    if not first and not noisy:
        return 0, "within measured limits"
    retry = measure(2)
    second = compare(baseline, retry)
    if retry_noise := unstable(retry):
        return 2, f"inconclusive: unstable rerun: {retry_noise}"
    if noisy and second:
        return 2, f"inconclusive: unstable first set; signals on rerun: {sorted(second)}"
    repeated = sorted(first.keys() & second.keys())
    if repeated:
        return 1, f"repeated regression (phase, method, metric): {repeated}"
    if second:
        return 2, f"inconclusive: new signals on rerun: {sorted(second)}"
    return 0, f"not reproduced on rerun: {sorted(set(first) | set(noisy))}"
