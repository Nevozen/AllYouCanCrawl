"""Exercise the gate offline. No timing assertions on shared CI hardware."""
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "bench"))
import regression


def rows(expected):
    return [
        dict(reference, phase=phase, method=method, sample=i, runner="pinned",
             elapsed_s=1.0, cpu_s=0.9, peak_bytes=10000, sent_bytes=2000,
             received_bytes=12000, persisted_bytes=0)
        for (phase, method), reference in expected.items() for i in range(1, 6)
    ]


class Regression(unittest.TestCase):
    def setUp(self):
        self.expected = regression.workloads("static", 100)
        self.raw = rows(self.expected)
        self.base = self.series(self.raw)
        self.wall = ("cold", "minimal", "elapsed_s")
        self.memory = ("warm", "spider", "peak_bytes")

    def series(self, samples):
        return regression.series(samples, self.expected, 5, "pinned")

    def test_corrupt_or_incompatible_results_never_get_a_timing_retry(self):
        for field, value in [
            ("errors", 1), ("records", 99), ("requests", 101), ("body_bytes", 0),
            ("decoded_bytes", 1), ("corpus_sha256", "changed"), ("runner", "other"),
            ("elapsed_s", float("nan")), ("cpu_s", -1), ("peak_bytes", None),
        ]:
            attempts = []

            def broken(attempt):
                attempts.append(attempt)
                row = {**self.raw[0], "elapsed_s": 0.01, field: value}
                return self.series([row, *self.raw[1:]])

            with self.subTest(field=field), self.assertRaises(ValueError):
                regression.check(self.base, broken)
            self.assertEqual(attempts, [1])

    def test_duplicates_missing_cells_and_too_few_samples_are_not_comparable(self):
        for data in [self.raw[:-1], self.raw[5:], [self.raw[1], *self.raw[1:]]]:
            with self.assertRaises(ValueError):
                self.series(data)
        with self.assertRaises(ValueError):
            regression.series([], self.expected, 4, "pinned")

    def test_refresh_cannot_claim_a_speedup_by_skipping_changes(self):
        expected = regression.workloads("refresh", 100)
        data = rows(expected)
        regression.series(data, expected, 5, "pinned")
        changed = next(row for row in data if row["phase"] == "refresh-10"
                       and row["method"] == "conditional")
        changed["not_modified"] = 100
        changed["body_bytes"] = 0
        with self.assertRaises(ValueError):
            regression.series(data, expected, 5, "pinned")

    def test_offline_replay_requires_all_days_and_no_http(self):
        expected = regression.workloads("replay", 10)
        data = [{**row, "received_bytes": 0, "sent_bytes": 0} for row in rows(expected)]
        regression.series(data, expected, 5, "pinned")
        for field, value in [("records", 69), ("requests", 1), ("received_bytes", 1)]:
            with self.assertRaises(ValueError):
                regression.series([{**data[0], field: value}, *data[1:]], expected, 5, "pinned")

    def test_noise_band_and_single_outlier_do_not_trigger_a_retry(self):
        baseline = {**self.base, self.wall: [0.98, 0.99, 1.0, 1.01, 1.02]}
        candidate = {**self.base, self.wall: [1.07, 1.07, 1.07, 1.07, 8.0]}
        attempts = []

        def measure(attempt):
            attempts.append(attempt)
            return candidate

        self.assertEqual(regression.check(baseline, measure)[0], 0)
        self.assertEqual(attempts, [1])

    def test_web_methods_must_match_their_own_input_and_have_no_io(self):
        expected = regression.workloads("web", 10)
        data = [{**row, "received_bytes": 0, "sent_bytes": 0} for row in rows(expected)]
        regression.series(data, expected, 5, "pinned")
        html = expected["html", "css"]
        other = expected["json", "infer"]
        for bad in [{"corpus_sha256": other["corpus_sha256"]}, {"records": html["records"] - 1},
                    {"persisted_bytes": 1}, {"requests": 1}, {"decoded_bytes": other["decoded_bytes"]}]:
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                regression.series([{**data[0], **bad}, *data[1:]], expected, 5, "pinned")

    def test_only_a_regression_in_the_same_cell_and_metric_is_confirmed(self):
        slow = {**self.base, self.wall: [1.06] * 5}
        bigger = {**self.base, self.memory: [12000] * 5}
        for rerun, status in [(self.base, 0), (slow, 1), (bigger, 2)]:
            attempts = []

            def measure(attempt):
                attempts.append(attempt)
                return slow if attempt == 1 else rerun

            self.assertEqual(regression.check(self.base, measure)[0], status)
            self.assertEqual(attempts, [1, 2])

    def test_new_persistent_work_is_not_hidden_by_a_zero_baseline(self):
        key = ("warm", "minimal", "persisted_bytes")
        changed = {**self.base, key: [1] * 5}
        self.assertIn(key, regression.compare(self.base, changed))

    def test_noisy_hardware_is_inconclusive_not_a_code_regression(self):
        noisy = {**self.base, self.wall: [0.6, 0.8, 1.2, 1.6, 2.0]}
        slow = {**self.base, self.wall: [1.2] * 5}
        self.assertEqual(regression.check(noisy, lambda _: self.fail("bad baseline"))[0], 2)
        self.assertEqual(regression.check(self.base, lambda _: noisy)[0], 2)
        self.assertEqual(regression.check(self.base, lambda n: noisy if n == 1 else slow)[0], 2)
        self.assertEqual(regression.check(self.base, lambda n: noisy if n == 1 else self.base)[0], 0)
