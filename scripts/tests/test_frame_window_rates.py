"""Whole-window rates and host snapshots must never be interchanged."""
import csv
import io
import runpy
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path


SCRIPT = Path(__file__).resolve().parents[1] / "frame-report.py"
MODULE = runpy.run_path(str(SCRIPT))
START = "[launcher] Play \u2022 synthetic.exe"


def host(fps, draws=4000):
    return f"host: {fps} fps, 60.0 ms/frame, {draws} draws/frame"


def timing(frames, us):
    return f"times between presents over {frames} frames: median 50.0; total interval {us} us"


def summary(*lines, min_draws=0):
    result, = MODULE["report"](MODULE["parse"]([START, *lines], min_draws))
    return result


class WindowRateTest(unittest.TestCase):
    def assert_rates(self, row, measured, snapshots):
        self.assertEqual(tuple(row[k + "_window_fps"] for k in ("min", "median", "max")), measured)
        self.assertEqual(tuple(row["host_snapshot_" + k + "_fps"] for k in ("min", "median", "max")),
                         snapshots)

    def test_complete_single_window_uses_total_not_snapshot_or_rounded_seconds(self):
        row = summary(timing(104, 5632090), host(13.9, 2338))
        self.assertEqual(row["base_fps"], 18.47)
        self.assertEqual(row["seconds"], 5.63)
        self.assert_rates(row, (18.47,) * 3, (13.9,) * 3)

    def test_round_displayed_seconds_only_after_rate_computation(self):
        row = summary(timing(104, 5634900), host(13.9))
        self.assertEqual(round(104 / row["seconds"], 2), 18.47)
        self.assertEqual(row["base_fps"], 18.46)
        self.assert_rates(row, (18.46,) * 3, (13.9,) * 3)

    def test_one_window_rates_do_not_drift_at_a_half_cent(self):
        for n, us, expected in ((84, 8960000, 9.38), (88, 5632000, 15.62)):
            with self.subTest(n=n, us=us):
                intervals = [us // n] * (n - 1)
                intervals.append(us - sum(intervals))
                row = summary(f"frame sample shown={n} intervals_us={intervals}", timing(n, us), host(10))
                self.assertEqual((row["base_fps"], row["shown_fps"]), (expected, expected))
                self.assert_rates(row, (expected,) * 3, (10,) * 3)

    def test_zero_or_invalid_timing_has_no_rate(self):
        for bad in (timing(0, 5000000), timing(100, 0), timing(100, -1), timing(100, "bad"),
                    "frame sample shown=2 intervals_us=[100000, 0]"):
            with self.subTest(bad=bad):
                row = summary(bad, host(19))
                self.assertEqual(row["timed_windows"], 0)
                self.assertNotIn("base_fps", row)
                self.assert_rates(row, (None,) * 3, (19,) * 3)

    def test_weighted_base_is_not_the_median_of_rates(self):
        row = summary(timing(100, 5000000), host(12.5), timing(100, 10000000), host(42.5))
        self.assertEqual(row["base_fps"], 13.33)
        self.assert_rates(row, (10, 15, 20), (12.5, 27.5, 42.5))

    def test_raw_only_and_timing_records_do_not_double_count(self):
        row = summary("frame sample shown=2 intervals_us=[100000, 100000]", host(30),
                      "frame sample shown=2 intervals_us=[40000, 60000]", timing(2, 100000), host(11))
        self.assert_rates(row, (10, 15, 20), (11, 20.5, 30))
        self.assertEqual((row["frames"], row["base_fps"], row["shown_fps"]), (4, 13.33, 13.33))
        self.assertEqual((row["timed_windows"], row["raw_windows"], row["p50_ms"]), (2, 2, 100))

    def test_incomplete_windows_are_never_mixed(self):
        for lines in [(host(16), host(72)), (timing(51, 5100000), host(16), host(72))]:
            with self.subTest(lines=lines):
                row = summary(*lines)
                self.assert_rates(row, (None,) * 3, (16, 44, 72))
                self.assertNotIn("base_fps", row)

    def test_filtered_menu_does_not_invalidate_play(self):
        row = summary(host(90, 2), timing(101, 5050000), host(31), min_draws=2500)
        self.assert_rates(row, (20,) * 3, (31,) * 3)
        self.assertEqual((row["windows"], row["frames"]), (1, 101))

    def test_command_line_preserves_headers_and_blanks_incomplete_legacy_row(self):
        lines = [START, host(90), "[launcher] Play finished", START, timing(107, 5000000), host(13)]
        with tempfile.TemporaryDirectory() as folder:
            log = Path(folder) / "fixture.log"
            log.write_text("\n".join(lines), encoding="utf-8-sig")
            csv_text = subprocess.check_output(
                [sys.executable, "-I", "-B", str(SCRIPT), str(log)], text=True)
        a, b = csv.DictReader(io.StringIO(csv_text))
        for key in ("median", "min", "max"):
            self.assertEqual(a[key + "_window_fps"], "")
            self.assertEqual(b[key + "_window_fps"], "21.4")
            self.assertEqual(a["host_snapshot_" + key + "_fps"], "90.0")
            self.assertEqual(b["host_snapshot_" + key + "_fps"], "13.0")
        self.assertEqual((a["base_fps"], b["base_fps"]), ("", "21.4"))


if __name__ == "__main__":
    unittest.main()
