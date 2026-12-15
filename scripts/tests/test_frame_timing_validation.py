"""Malformed explicit frame timings fail closed. No process or game required."""
import runpy
import unittest
from pathlib import Path


MODULE = runpy.run_path(str(Path(__file__).resolve().parents[1] / "frame-report.py"))
START = "[launcher] Play \u2022 synthetic.exe"
HOST = "host: 10.1 fps, 99.0 ms/frame, 4000 draws/frame"
RAW = "frame sample shown=2 intervals_us=[100000, 100000]"


def timing(n, us):
    return f"times between presents over {n} frames: median 50.0; total interval {us} us"


def summary(*lines):
    row, = MODULE["report"](MODULE["parse"]([START, *lines, HOST], 0))
    return row


class TimingValidationTest(unittest.TestCase):
    def assert_untimed(self, *lines):
        row = summary(*lines)
        self.assertEqual((row["windows"], row["timed_windows"], row["raw_windows"]), (1, 0, 0))
        for key in ("base_fps", "shown_fps", "median_window_fps", "p50_ms", "p95_ms", "max_ms"):
            self.assertIsNone(row.get(key), key)

    def test_invalid_total_is_not_rescued_by_unpaired_raw_intervals(self):
        for value in (0, -1, "1.5", "NaN", "", 2**64, "9" * 320, "9" * 5000):
            for bad in (timing(value, 200000), timing(2, value)):
                for prefix in ([], [RAW]):
                    with self.subTest(value=str(value)[:22], prefix=bool(prefix)):
                        self.assert_untimed(*prefix, bad)

    def test_reject_invalid_individual_durations_and_untyped_scalars(self):
        for value in (0, -1, "1.5", "NaN", "", 2**32, "9" * 320, "9" * 5000):
            with self.subTest(value=str(value)[:22]):
                self.assert_untimed(f"frame sample intervals_us=[100000, {value}]")
        for value in ("timing=0", "intervals=0", "timing=...", "batch=1", "unknown=0"):
            self.assert_untimed("frame sample " + value)

    def test_correct_summary_survives_invalid_raw_without_percentiles(self):
        row = summary("frame sample shown=2 intervals_us=[100000, 0]", timing(2, 200000))
        self.assertEqual((row["base_fps"], row["timed_windows"], row["raw_windows"]), (10, 1, 0))
        self.assertNotIn("p50_ms", row)
        self.assertNotIn("shown_fps", row)

    def test_keep_genuine_numeric_fields_and_u32_max(self):
        row = summary("frame sample shown=2 cpu=Some(20.1) system_cpu=Some(43.2) "
                      "thread=None gpu_busy=85.0 pso_wait_us=Some(500) resident_mb=1024 "
                      "free_mb=Some(2345) commit_mb=Some(3242) vram_mb=Some(2222) "
                      "budget_mb=Some(4096) intervals_us=[4294967295, 1]", timing(2, 4294967296))
        self.assertEqual(row["frames"], 2)
        self.assertEqual(row["max_ms"], 4294967.295)
        self.assertNotIn("median_thread", row)
        self.assertEqual(row["pso_worker_ms_per_frame"], .25)
        for key, value in (("cpu", 20.1), ("system_cpu", 43.2), ("gpu_busy", 85),
                           ("resident_mb", 1024), ("free_mb", 2345), ("commit_mb", 3242),
                           ("vram_mb", 2222), ("budget_mb", 4096)):
            self.assertEqual(row["median_" + key], value)

    def test_malformed_host_discards_pending_instead_of_lending_it_to_the_next_window(self):
        for value in ("...", "1.2.3", "-1", "NaN", "1e9", "9" * 320, "9" * 5000):
            for token in ("10.1 fps", "99.0 ms/frame", "4000 draws/frame"):
                bad = HOST.replace(token, value + " " + token.split(" ")[1])
                with self.subTest(token=token, value=value[:16]):
                    self.assert_untimed(RAW, timing(2, 200000), bad)
        for bad in (HOST.replace("10.1", str(2**32)), HOST.replace("4000", str(2**64)),
                    "host: 10.1 fps, 99.0 ms/frame", "host: 10.1 fps, ???, 4000 draws/frame"):
            self.assert_untimed(RAW, bad)

    def test_malformed_host_breaks_ancillary_links_but_does_not_poison_next_window(self):
        row = summary(timing(2, 200000), HOST, "host: NaN fps, 80 ms/frame, 4000 draws/frame",
                      "LARP_CARD_TIMES mesh-shader draws 8.0, other draws 4.0, dispatches 1.0",
                      "mesh batch sample batches=2 jobs=128 slots=512 full=0 conversions=2 "
                      "missed=0 conversion_ms=0.1", timing(5, 800000))
        self.assertEqual((row["windows"], row["frames"], row["base_fps"]), (2, 7, 7))
        self.assertNotIn("median_mesh_ms", row)
        self.assertNotIn("mesh_jobs", row)

    def test_full_native_host_line_and_nonheadline_host_logs(self):
        prefix = "[stderr] 2026-12-14T15:00:00.000000Z INFO larp_gpu::host: "
        native = ("9.0 fps, 111.1 ms/frame (1.0 ms preparing: copies 0.1 ms 1.0 MB; "
                  "2.0 ms on the GPU; 0.0 ms copying back 0.0 MB), 4200 draws/frame; "
                  "dropped per frame: 0 without a host pipeline (0 being made), 0 indirect executions")
        row = summary(prefix + RAW, prefix + timing(2, 200000), prefix + "some other report",
                      prefix + native, prefix + timing(8, 800000))
        self.assertEqual((row["frames"], row["base_fps"], row["raw_windows"]), (10, 10, 1))
        self.assertEqual((row["host_snapshot_min_fps"], row["max_draws_snapshot"]), (9, 4200))

    def test_native_f32_exponents_and_optional_fields(self):
        row = summary("frame sample shown=2 cpu=Some(1.2e-6) thread=Some(5e+0) "
                      "gpu_busy=78.6 system_cpu=None intervals_us=[100000, 100000]")
        self.assertEqual((row["median_cpu"], row["median_thread"], row["median_gpu_busy"]), (0, 5, 78.6))
        self.assertNotIn("median_system_cpu", row)
        self.assertEqual(row["shown_fps"], 10)

    def test_malformed_metadata_never_supplies_a_partial_value(self):
        for value in ("Some(12", "12)", "Some(NaN)", "1.2.3", "1e309", "9" * 320):
            with self.subTest(value=value[:16]):
                row = summary("frame sample cpu=" + value + " intervals_us=[100000, 100000]")
                self.assertNotIn("median_cpu", row)
                self.assertEqual(row["base_fps"], 10)
        for value in ("1.5", "1e1", str(2**64), "Some(2"):
            with self.subTest(value=value):
                row = summary("frame sample shown=" + value + " intervals_us=[100000, 100000]")
                self.assertNotIn("shown_fps", row)
                self.assertEqual(row["base_fps"], 10)


    def test_native_ranks_and_adjacent_steps_gate_only_raw_dependent_fields(self):
        flat = [50000] * 100
        peak = [10000, 10000, 90000, 90000] + [50000] * 96
        reordered = [10000, 10000] + [50000] * 96 + [90000, 90000]
        head = "times between presents over 100 frames: "
        tail = "; total interval 5000000 us"
        equal = (head + "shortest 50.0 ms, median 50.0, 95th percentile 50.0, 99th 50.0, "
                 "longest 50.0; change from one to the next: median 0.0 ms, 95th percentile 0.0, largest 0.0" + tail)
        uneven = (head + "shortest 10.0 ms, median 50.0, 95th percentile 50.0, 99th 90.0, "
                  "longest 90.0; change from one to the next: median 0.0 ms, 95th percentile 0.0, largest 80.0" + tail)
        def run(samples, record):
            return summary("frame sample shown=100 pso_wait_us=1000 intervals_us=" + str(samples), record)

        self.assertEqual(run(flat, equal)["low_1pct_fps"], 20)
        self.assertEqual(run(peak, uneven)["low_1pct_fps"], 11.11)
        for samples, record in ((flat, uneven), (peak, equal), (reordered, uneven),
                                (flat, equal.replace(", 99th 50.0", ""))):
            row = run(samples, record)
            self.assertEqual((row["base_fps"], row["timed_windows"], row["raw_windows"]), (20, 1, 0))
            for key in ("p99_ms", "shown_fps", "low_1pct_fps", "pso_worker_ms_per_frame"):
                self.assertIsNone(row.get(key), key)

    def test_shortest_only_rounding_ties(self):
        for value in (49950, 50050, 49949, 50051):
            row = summary(f"frame sample intervals_us=[{value}, {value}]",
                          f"times between presents over 2 frames: shortest 50.0 ms; total interval {2 * value} us")
            self.assertEqual(row["raw_windows"], int(abs(value - 50000) <= 50))
            self.assertEqual(row["timed_windows"], 1)

    def test_legacy_sample_without_summary_still_works(self):
        row = summary(RAW, "times between presents over 2 frames: median 100.0 ms")
        self.assertEqual((row["base_fps"], row["shown_fps"], row["p50_ms"]), (10, 10, 100))


if __name__ == "__main__":
    unittest.main()
