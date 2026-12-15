"""Synthetic parity for scored routes; no actual game, launcher or captured logs."""
import runpy
import unittest
from pathlib import Path

M = runpy.run_path(str(Path(__file__).resolve().parents[1] / "frame-report.py"))
START = "[launcher] Play \u2022 synthetic.exe"

def summary(lines, gate):
    row, = M["report"](M["parse"]([START, *lines], gate))
    return row

def window(n, draws):
    return [f"times between presents over {n} frames: median 50.0; total interval 1000000 us",
            f"host: {n} fps, {1000/n:.1f} ms/frame, {draws} draws/frame"]

class RouteDrawFilterTest(unittest.TestCase):
    def test_scored_route_does_not_drop_the_candidate_slow_window(self):
        a = [*window(20, 3000), *window(10, 2600)]
        b = [*window(20, 3000), *window(10, 2400)]
        for lines in (a, b):
            row = summary(lines, 0)
            self.assertEqual((row["windows"], row["frames"], row["base_fps"]), (2, 30, 15))
        # The default CSV filter is intentionally diagnostic, never a route score.
        self.assertEqual(summary(a, 2500)["base_fps"], 15)
        self.assertEqual(summary(b, 2500)["base_fps"], 20)

    def test_sub_threshold_stalls_can_still_hurt_frame_pacing(self):
        periods = [16667, 50000] * 60  # At least 100 complete intervals for a reported 1% low.
        row = summary([f"frame sample shown={len(periods)} intervals_us={periods}", window(30, 3000)[1]], 0)
        self.assertEqual((row["base_fps"], row["p99_ms"], row["low_1pct_fps"]), (30, 50, 20))
        self.assertEqual(sum(p >= 65000 for p in periods), 0)

if __name__ == "__main__":
    unittest.main()
