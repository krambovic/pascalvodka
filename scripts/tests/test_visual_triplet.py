"""Offline visual-triplet CLI tests, with generated P6 and raw planes only."""
import json
from pathlib import Path
from struct import pack
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "visual-triplet.py"
OLD, NEW, CONTROL = [280, 156, 3, 3], [287, 156, 3, 3], [260, 156, 3, 3]
EXAMPLE_BUILD = "6151e2fd4f0e4120e736c92559506973d05a4393"


def demo(folder, *, raw, delayed=False, offset=0):
    folder.mkdir()
    w, h = 560, 312
    if raw:
        lo, hi = pack("<I", 0x50140280), pack("<I", 0x6D1B4368)
        header, ext = b"", "r11"
    else:
        lo, hi = bytes([35, 10, 32]), bytes([131, 106, 128])
        header, ext = b"P6\r\n# test\n560 312\n255\r\n", "ppm"
    for i, (x, y, rw, rh) in enumerate([OLD, OLD if delayed else NEW, NEW]):
        data = bytearray(lo * (w * h))
        bpp = len(lo)
        for yy in range(y, y + rh):
            start = bpp * (yy*w + x)
            data[start:start+bpp*rw] = hi * rw
        (folder / f"frame{i}.{ext}").write_bytes(header + data)
    manifest = {
        "schema": 1, "build": EXAMPLE_BUILD, "case": "synthetic-560x312-turn",
        "profile": "fixed synthetic profile", "route": "fixed fabricated path",
        "camera": "point moving from old to new",
        "render_size": [1120, 624], "framegen": "off",
        "sampling": {"basis": "guest-base-present", "clock_id": "fabricated-clock-v1"},
        "variant": "delayed" if delayed else "reference",
        "source": {"stage": "linear-post-bound" if raw else "final-scene",
                   "id": "fabricated-point", "version": "synthetic-v1",
                   "size": [w, h], "mip": 0},
        "frames": [{"frame": 40+offset+i, "event": event, "file": f"frame{i}.{ext}",
                    "relative_us": (i - 1) * 83333}
                   for i, event in enumerate(("before", "at", "after"))],
        "regions": {"old": OLD, "new": NEW, "control": CONTROL},
    }
    path = folder / "clip.json"
    path.write_text(json.dumps(manifest), encoding="utf-8")
    return path


class VisualTripletTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        temp = tempfile.TemporaryDirectory(prefix="vodka-visual-triplet-")
        cls.addClassCleanup(temp.cleanup)
        cls.root = Path(temp.name)
        cls.raw = demo(cls.root / "raw", raw=True)
        cls.ppm = demo(cls.root / "ppm", raw=False)
        cls.delayed_raw = demo(cls.root / "delayed_raw", raw=True, delayed=True, offset=40)
        cls.delayed_ppm = demo(cls.root / "delayed_ppm", raw=False, delayed=True, offset=40)

    def cli(self, a, b, status, code, *opts, reason=""):
        result = subprocess.run(
            [sys.executable, "-IB", str(SCRIPT), "compare", str(a), str(b), *opts],
            capture_output=True, encoding="utf-8", timeout=15, check=False,
        )
        self.assertEqual(result.returncode, code, (result.stderr, result.stdout[:500]))
        data = json.loads(result.stdout)
        self.assertEqual(data["status"], status)
        self.assertEqual(result.stderr, "")
        self.assertIn(reason, data.get("reason", ""))
        return data

    def change(self, path, modify):
        m = json.loads(path.read_text(encoding="utf-8"))
        modify(m)
        copy = path.with_name(f"{self._testMethodName}.json")
        copy.write_text(json.dumps(m), encoding="utf-8")
        return copy

    def delayed(self, good, stale):
        r = self.cli(good, stale, "FAIL", 1)
        self.assertEqual(r["global_max_mean_delta"], [0, 0, 0])
        for name, n in {"old": 9, "new": 9, "control": 0}.items():
            self.assertEqual(r["regions"][name]["pixels_over_tolerance_before_at_after"],
                             [0, n, 0])
        self.assertEqual(r["baseline"]["frames"][2]["sha256"], r["candidate"]["frames"][2]["sha256"])
        return r["regions"]["old"]["max_step_error_into_at_and_after"]

    def test_raw_matched_repeat(self):
        path = demo(self.root / "repeat_raw", raw=True, offset=100)
        out = self.cli(self.raw, path, "PASS", 0)
        self.assertEqual(out["relative_time_error_us"], [0, 0, 0])
        self.assertIn("not independently verified", out["provenance"])
        self.assertEqual(out["regions"]["old"]["baseline_mean_rgb_before_at_after"][0], [13/32]*3)

    def test_ppm_matched_repeat(self):
        path = demo(self.root / "repeat_ppm", raw=False, offset=100)
        out = self.cli(self.ppm, path, "PASS", 0)
        self.assertEqual(out["regions"]["control"]["baseline_mean_rgb_before_at_after"][0],
                         [35/255, 10/255, 32/255])

    def test_raw_delayed_with_equal_average(self):
        self.assertEqual(self.delayed(self.raw, self.delayed_raw), [0.375, 0.375])

    def test_ppm_delayed_with_equal_average(self):
        self.assertEqual(self.delayed(self.ppm, self.delayed_ppm), [96/255, 96/255])

    def test_temporal_and_pixel_tolerances_are_independent(self):
        self.cli(self.raw, self.delayed_raw, "FAIL", 1, "--pixel-tol", "0.375")
        self.cli(self.raw, self.delayed_raw, "PASS", 0, "--pixel-tol", "0.375", "--step-tol", "0.375")

    def test_ppm_exact_one_code_tolerance(self):
        path = demo(self.root / "one_code", raw=False)
        frame = path.parent / "frame0.ppm"
        data = bytearray(frame.read_bytes())
        pos = len(data) - 560*312*3 + (156*560+280)*3
        data[pos] += 1
        frame.write_bytes(data)
        self.cli(self.ppm, path, "FAIL", 1)
        tol = repr(1/255)
        self.cli(self.ppm, path, "PASS", 0, "--pixel-tol", tol, "--step-tol", tol)

    def test_ppm_rejects_truncation_and_trailing_bytes(self):
        path = demo(self.root / "malformed_ppm", raw=False)
        frame = path.parent / "frame0.ppm"
        original = frame.read_bytes()
        for data in (original[:-1], original + b"\x00"):
            with self.subTest(length=len(data)):
                frame.write_bytes(data)
                self.cli(self.ppm, path, "INVALID", 2, reason="declared pixel payload")

    def test_raw_rejects_nonfinite_and_non_tight_input(self):
        path = demo(self.root / "malformed_raw", raw=True)
        frame = path.parent / "frame0.r11"
        original = frame.read_bytes()
        frame.write_bytes(pack("<I", 0x7c0) + original[4:])
        self.cli(self.raw, path, "INVALID", 2, reason="non-finite raw pixels")
        frame.write_bytes(original[:-4])
        self.cli(self.raw, path, "INVALID", 2, reason="tightly packed")

    def test_unmatched_stage_is_invalid(self):
        self.cli(self.raw, self.ppm, "INVALID", 2, reason="unmatched metadata: source")
        p = self.change(self.ppm, lambda m: m["source"].update(stage="final-composited"))
        self.cli(self.ppm, p, "INVALID", 2, reason="unmatched metadata: source")

    def test_unmatched_source_identity_version_or_mip(self):
        for key, value in (("id", "other"), ("version", "v2"), ("mip", 1)):
            with self.subTest(key=key):
                p = self.change(self.raw, lambda m: m["source"].update({key: value}))
                self.cli(self.raw, p, "INVALID", 2, reason="unmatched metadata: source")

    def test_time_tolerance_is_explicit(self):
        p = self.change(self.raw, lambda m: m["frames"][0].update(relative_us=-85133))
        self.cli(self.raw, p, "INVALID", 2, reason="unmatched relative frame timing")
        self.cli(self.raw, p, "INVALID", 2, "--time-tol-us", "1799",
                 reason="unmatched relative frame timing")
        r = self.cli(self.raw, p, "PASS", 0, "--time-tol-us", "1800")
        self.assertEqual(r["relative_time_error_us"], [1800, 0, 0])

    def test_invalid_time_anchor_or_clock(self):
        p = self.change(self.raw, lambda m: m["frames"][1].update(relative_us=10))
        self.cli(self.raw, p, "INVALID", 2, reason="relative_us")
        p = self.change(self.raw, lambda m: m["sampling"].update(clock_id="other"))
        self.cli(self.raw, p, "INVALID", 2, reason="unmatched metadata: sampling")

    def test_route_or_camera_mismatch(self):
        for key in ("route", "camera"):
            with self.subTest(key=key):
                p = self.change(self.raw, lambda m: m.update({key: "other"}))
                self.cli(self.raw, p, "INVALID", 2, reason=f"unmatched metadata: {key}")

    def test_generated_frames_are_not_base_samples(self):
        p = self.change(self.raw, lambda m: m.update(framegen="on"))
        self.cli(self.raw, p, "INVALID", 2, reason="framegen must be off")

    def test_frames_must_be_consecutive(self):
        p = self.change(self.raw, lambda m: m["frames"][1].update(frame=100))
        self.cli(self.raw, p, "INVALID", 2, reason="frames must be consecutive")

    def test_regions_must_be_disjoint_in_bounds(self):
        p = self.change(self.raw, lambda m: m["regions"].update(old=NEW))
        self.cli(self.raw, p, "INVALID", 2, reason="ROI overlap")
        p = self.change(self.raw, lambda m: m["regions"].update(old=[560, 156, 3, 3]))
        self.cli(self.raw, p, "INVALID", 2, reason="ROI outside frame")

    def test_files_are_unique_local_basenames(self):
        for name in ("../frame0.r11", "frame1.r11", "X:\\frame0.r11"):
            with self.subTest(name=name):
                p = self.change(self.raw, lambda m: m["frames"][0].update(file=name))
                self.cli(self.raw, p, "INVALID", 2, reason="distinct file basenames")

    def test_duplicate_json_fields_are_invalid(self):
        p = self.root / "duplicate.json"
        p.write_text('{"schema":1,"schema":1}', encoding="utf-8")
        self.cli(self.raw, p, "INVALID", 2, reason="duplicate JSON field")


if __name__ == "__main__":
    unittest.main()
