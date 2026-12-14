import runpy
import unittest
from pathlib import Path


MODULE = runpy.run_path(str(Path(__file__).resolve().parents[1] / "frame-report.py"))
FRAME = "host: 12.0 fps, 83.3 ms/frame, 4000 draws/frame"
SAMPLE = "mesh batch sample batches=2 jobs=128 slots=512 full=0 conversions=2 missed=0 conversion_ms=0.1024"


def summaries(*lines):
    rows = MODULE["parse"](["[launcher] Play synthetic", *lines], 2500)
    return list(MODULE["report"](rows))


class ReportTest(unittest.TestCase):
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
                                  "[launcher] Play finished", "[launcher] Play synthetic",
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
