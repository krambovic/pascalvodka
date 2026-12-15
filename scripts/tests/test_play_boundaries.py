"""Synthetic UTF-8 launcher lifecycle only. No launcher or game is run."""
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
START = "[launcher] Play \u2022 Apps [local]/\u0438\u0433\u0440\u0430.exe"
FIRST = ["times between presents over 55 frames: median 50.0; total interval 5000000 us",
         "host: 10.1 fps, 99.0 ms/frame, 4000 draws/frame"]
SECOND = ["times between presents over 101 frames: median 40.0; total interval 5000000 us",
          "host: 19.1 fps, 52.3 ms/frame, 4001 draws/frame"]
ENDS = [
    "Play finished", "Game stopped", "Play ended unexpectedly",
    "Play ended with exit code 101 (0x00000065)",
    "Play stopped on an internal VODKA error (0xc0000409): panicked at src/example.rs:1:2.",
    "Play stopped on an error the game or a graphics component did not handle (0xE06D7363)",
    "Prepare Shaders \u2022 test.exe", "NVIDIA Shader Profile \u2022 test.exe",
]


def summary(lines):
    return [(r["run"], r["frames"]) for r in MODULE["report"](MODULE["parse"](lines, 0))]


class PlayBoundaryTest(unittest.TestCase):
    def test_only_real_starts_count_and_all_terminators_close_the_window(self):
        for text in ENDS:
            with self.subTest(text=text):
                stop = "[launcher] " + text
                self.assertEqual(summary([START, *FIRST, stop, *SECOND]), [(1, 55)])
                self.assertEqual(summary([START, *FIRST, stop, *SECOND, START, *SECOND]), [(1, 55), (2, 101)])

    def test_an_empty_run_keeps_its_number_and_cannot_lend_a_pending_window(self):
        stop = "[launcher] Play ended unexpectedly"
        self.assertEqual(summary([START, FIRST[0], stop, START, *SECOND]), [(2, 101)])
        self.assertEqual(summary([START, *FIRST, START, *SECOND]), [(1, 55), (2, 101)])

    def test_non_native_wrap_is_not_a_valid_launch(self):
        for marker in [*("[launcher] " + s for s in ENDS), "[launcher] Play synthetic",
                       "[launcher] Play \u2022 ", "[launcher] Play \u2022   ", "[launcher] Play bullet.exe",
                       "[launcher] Playback \u2022 a.exe", "[launcher] play \u2022 a.exe",
                       "[launcher] unknown wrapper"]:
            with self.subTest(marker=marker), self.assertRaisesRegex(ValueError, "Incomplete launcher log"):
                summary([marker, *FIRST])

    def test_embedded_prefixes_and_non_lifecycle_launcher_notes_are_ignored(self):
        lines = [START, "[stderr] " + START, "[stdout] " + START, "prefix " + START,
                 "[launcher] Warning: found 1 foreign file(s) in shader-replace",
                 "[launcher] NVIDIA driver shader heap profile applied.",
                 "[launcher] " + FIRST[1], *FIRST]
        self.assertEqual(summary(lines), [(1, 55)])
        self.assertEqual(summary(FIRST), [])  # Direct logs use bench.ps1, as before.

    def test_launcher_copy_and_mixed_text_are_not_original_logs(self):
        copied = ["[00:00:00] [launcher] " + START,
                  *("[00:00:01] [stderr] " + x for x in FIRST),
                  "[00:00:02] [launcher] [launcher] Game stopped",
                  "[00:00:03] [launcher] " + START,
                  *("[00:00:04] [stdout] " + x for x in SECOND)]
        with self.assertRaisesRegex(ValueError, "Launcher Copy text"):
            summary(copied)
        for src in ("launcher", "stdout", "stderr"):
            with self.subTest(src=src), self.assertRaisesRegex(ValueError, "Launcher Copy text"):
                summary([START, *FIRST, f"\x1b[32m[23:59:59] [{src}] message\x1b[0m", *SECOND])
        self.assertEqual(summary([START, "[24:00:00] [stderr] different form",
                                  "[00:00:00] [debug] different source", *FIRST]), [(1, 55)])

    def test_cli_handles_bom_crlf_and_color_without_accepting_incomplete_wrap(self):
        with tempfile.TemporaryDirectory() as folder:
            log = Path(folder) / "fixture.log"

            def run(lines):
                log.write_bytes(("\r\n".join(lines) + "\r\n").encode("utf-8-sig"))
                return subprocess.run([sys.executable, "-I", "-B", str(SCRIPT), str(log)],
                                      text=True, capture_output=True)

            proc = run(["\x1b[34m" + START + "\x1b[0m", FIRST[0],
                        "[stderr] INFO \x1b[32mlarp_gpu::host:\x1b[0m " + FIRST[1].removeprefix("host: "),
                        "\x1b[31m[launcher] Game stopped\x1b[0m", *SECOND])
            self.assertEqual(proc.returncode, 0, proc.stderr)
            row, = csv.DictReader(io.StringIO(proc.stdout))
            self.assertEqual((row["run"], row["frames"], row["base_fps"]), ("1", "55", "11.0"))
            reject = run([*FIRST, "[launcher] Game stopped"])
            self.assertEqual(reject.returncode, 2)
            self.assertIn("Incomplete launcher log", reject.stderr)
            self.assertNotIn("Traceback", reject.stderr)


if __name__ == "__main__":
    unittest.main()
