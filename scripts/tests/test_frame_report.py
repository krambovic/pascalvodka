import runpy
import unittest
from pathlib import Path


MODULE = runpy.run_path(str(Path(__file__).resolve().parents[1] / "frame-report.py"))
FRAME = "host: 12.0 fps, 83.3 ms/frame, 4000 draws/frame"
SAMPLE = "mesh batch sample batches=2 jobs=128 slots=512 full=0 conversions=2 missed=0 conversion_ms=0.1024"


def summaries(*lines):
    rows = MODULE["parse"](["[launcher] Play \u2022 synthetic.exe", *lines], 2500)
    return list(MODULE["report"](rows))


class ReportTest(unittest.TestCase):
    def test_xess_output_requires_complete_presentation_reports(self):
        intel = "XeSS frame generation: its swap chain presents multiplier=2"
        generated = "XeSS frame generation: generating shown=2"
        sample = "frame sample shown=3 shown_complete=true intervals_us=[100000, 100000]"
        row, = summaries(intel, generated, sample, FRAME)
        self.assertEqual((row["base_fps"], row["shown_fps"]), (10, 15))
        for marker in ("", "shown_complete=false", "shown_complete=truex", "shown_complete=true shown_complete=true"):
            bad = sample.replace("shown_complete=true", marker)
            row, = summaries(intel, generated, sample, FRAME, bad, FRAME)
            self.assertEqual(row["base_fps"], 10)
            self.assertNotIn("shown_fps", row)

    def test_active_xess_multiplier_not_request_or_startup_default(self):
        xess, fsr, off = summaries(
            "frame generation off at the start",
            "XeSS frame generation: its swap chain presents version=1.3.1 asked=4 most=2 multiplier=2",
            "XeSS frame generation: 12.0 presents a second, 23.8 pictures shown", FRAME,
            "FSR frame generation: on, 1 generated to each frame of the title (2x)", FRAME,
            "[launcher] Play finished", "[launcher] Play \u2022 synthetic.exe", "frame generation off at the start",
            "XeSS frame generation: requested 4x, running at 2x", FRAME,
        )
        self.assertEqual([xess["generation"], fsr["generation"], off["generation"]], ["XeSS 2x", "FSR 2x", "off"])

    def test_raw_percentiles_draw_snapshots_and_worst_interval(self):
        row, = summaries(
            "frame sample shown=2 intervals_us=[10000, 30000]",
            "times between presents over 2 frames: median 30.0; total interval 40000 us", FRAME,
            "frame sample shown=1 intervals_us=[800000]", FRAME.replace("4000", "5"),
            "frame sample shown=2 intervals_us=[20000, 100000]", FRAME.replace("4000", "3000"),
        )
        self.assertEqual((row["windows"], row["raw_windows"], row["timed_windows"]), (2, 2, 2))
        self.assertEqual((row["p50_ms"], row["max_ms"]), (30, 100))  # Rust takes upper middle.
        self.assertEqual((row["frames"], row["base_fps"], row["shown_fps"]), (4, 25, 25))
        self.assertEqual([row[k + "_draws_snapshot"] for k in ("min", "median", "max")], [3000, 3500, 4000])
        self.assertNotIn("low_1pct_fps", row)

    def test_low_is_inverse_of_mean_of_slowest_ceil_one_percent(self):
        intervals = [10000] * 99 + [20000, 80000]
        row, = summaries(f"frame sample shown=101 intervals_us={intervals}", FRAME)
        self.assertEqual(row["low_1pct_fps"], 20)

    def test_mixed_coverage_weights_exact_totals_without_inventing_tails(self):
        row, = summaries(
            "frame sample shown=100 intervals_us=" + str([10000] * 100), FRAME,
            "times between presents over 2 frames: median 500.0; total interval 1000000 us", FRAME,
        )
        self.assertEqual((row["raw_windows"], row["timed_windows"]), (1, 2))
        self.assertEqual((row["frames"], row["base_fps"]), (102, 51))
        for key in ("p50_ms", "p95_ms", "p99_ms", "max_ms", "low_1pct_fps", "shown_fps", "over_100ms"):
            self.assertNotIn(key, row)

    def test_missing_or_inconsistent_sample_is_not_pooled(self):
        row, = summaries("frame sample shown=2 intervals_us=[10000, 20000]", FRAME, FRAME)
        self.assertEqual((row["raw_windows"], row["timed_windows"]), (1, 1))
        self.assertNotIn("base_fps", row)
        self.assertNotIn("max_ms", row)
        row, = summaries("frame sample shown=1 intervals_us=[10000]",
                         "times between presents over 2 frames: median 30.0; total interval 40000 us", FRAME)
        self.assertEqual((row["raw_windows"], row["base_fps"]), (0, 50))
        self.assertNotIn("p95_ms", row)
        self.assertNotIn("shown_fps", row)

    def test_p95_half_index_matches_host(self):
        intervals = [40000] * 105 + [200000] * 6
        row, = summaries(f"frame sample shown=111 intervals_us={intervals}", FRAME)
        self.assertEqual(row["p95_ms"], 200)  # 110 * .95 = 104.5 -> index 105
        self.assertEqual(row["over_100ms"], 6)

    def test_p99_half_index_matches_host(self):
        intervals = [32000] * 149 + [200000] * 2
        row, = summaries(f"frame sample shown=151 intervals_us={intervals}", FRAME)
        self.assertEqual(row["p99_ms"], 200)  # 150 * .99 = 148.5 -> index 149
        self.assertEqual(row["p95_ms"], 32)

    def test_weights_jobs_by_batches_and_waits_by_intervals(self):
        row, = summaries(
            "frame sample shown=2 pso_wait_us=Some(3000) intervals_us=[100000, 90000]", FRAME, SAMPLE,
            "frame sample shown=1 pso_wait_us=Some(0) intervals_us=[80000]", FRAME,
            "mesh batch sample batches=1 jobs=256 slots=256 full=1 conversions=1 missed=0 conversion_ms=0.1000",
        )
        self.assertEqual(row["mesh_batches"], 3)
        self.assertEqual(row["mesh_full_batches"], 1)
        self.assertEqual(row["mesh_jobs_per_batch"], 128)
        self.assertEqual(row["mesh_fill_pct"], 50)
        self.assertEqual(row["median_mesh_conversion_ms"], 0.1012)
        self.assertEqual(row["pso_worker_ms_per_frame"], 1)

    def test_excludes_missing_timestamps_without_losing_occupancy(self):
        row, = summaries(FRAME, SAMPLE.replace("missed=0", "missed=3"),
                         FRAME, SAMPLE.replace("conversions=2", "conversions=0"))
        self.assertNotIn("median_mesh_conversion_ms", row)
        self.assertEqual(row["mesh_jobs"], 256)
        self.assertEqual(row["gpu_marks_missed"], 3)

    def test_filtered_menu_and_legacy_runs_stay_separate(self):
        first, second = summaries(FRAME, FRAME.replace("4000", "5"), SAMPLE,
                                  "[launcher] Play finished", "[launcher] Play \u2022 synthetic.exe",
                                  "frame sample shown=1 pso_wait_us=None intervals_us=[87000]", FRAME,
                                  "mesh batch sample batches=2 jobs=128")
        for row in (first, second):
            self.assertNotIn("mesh_jobs", row)
            self.assertNotIn("pso_worker_ms_per_frame", row)
        self.assertEqual(second["frames"], 1)

    def test_empty_batch_window_has_no_ratio(self):
        row, = summaries(FRAME, "mesh batch sample batches=0 jobs=0 slots=0 full=0 conversions=0 missed=0 conversion_ms=0.0000")
        self.assertEqual(row["mesh_batches"], 0)
        self.assertNotIn("mesh_fill_pct", row)
        self.assertNotIn("median_mesh_conversion_ms", row)


if __name__ == "__main__":
    unittest.main()
