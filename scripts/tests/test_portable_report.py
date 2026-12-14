"""Only inert byte strings in a temporary tree, never an executable or a live profile."""

import contextlib
import hashlib
import io
import json
import os
import runpy
import stat
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch


MAIN = runpy.run_path(str(Path(__file__).resolve().parents[1] / "portable-report.py"))["main"]
COMMIT = "abcdef123456" + "1" * 28
STAMP = b"VODKA-BUILD-ID:abcdef123456-20261214212345;"


class ReportTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.base = Path(tmp.name).resolve()
        self.root = self.base / "Private [A&B] \u0416"
        self.root.mkdir()
        self.core = self.root / "vodka.exe"
        self.gui = self.root / "vodka-launcher.exe"
        self.core.write_bytes(b"MZcore" + STAMP)
        self.gui.write_bytes(b"MZgui" + STAMP * 2)

    def invoke(self, code, *extra, root=None, commit=COMMIT):
        args = ["--root", str(root or self.root), "--expected-commit", commit, *extra]
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            self.assertEqual(MAIN(args), code)
        self.assertEqual(err.getvalue(), "")
        self.assertNotIn("Private", out.getvalue())
        self.assertNotIn(str(self.base), out.getvalue())
        return json.loads(out.getvalue())

    def test_read_only_pair_and_split_stamp(self):
        (self.root / "launcher-config.json").write_bytes(b"not JSON")
        (self.root / "cache").mkdir()
        (self.root / "cache" / "warm").write_bytes(b"unrelated")

        def tree():
            return {p: (p.stat().st_mtime_ns, p.read_bytes() if p.is_file() else None)
                    for p in self.root.rglob("*")}

        before = tree()
        with patch.dict(MAIN.__globals__, BLOCK=16):
            result = self.invoke(0, commit=COMMIT.upper())
        self.assertEqual(tree(), before)
        self.assertEqual(result["pair"], "matching-stamps")
        self.assertEqual(result["source"], "prefix-match")
        self.assertEqual(result["hashes"], "not-checked")
        self.assertEqual(result["core"]["sha256"], hashlib.sha256(self.core.read_bytes()).hexdigest())

    def test_pair_mismatch_is_not_an_old_complete_build(self):
        self.assertEqual(self.invoke(1, commit="b" * 40)["source"], "prefix-mismatch")
        self.gui.write_bytes(b"MZ" + STAMP.replace(b"2345;", b"2346;"))
        result = self.invoke(1)
        self.assertEqual((result["pair"], result["source"]), ("stamp-mismatch", "unknown"))

    def test_expected_hashes_detect_modified_bytes_with_unchanged_stamp(self):
        hashes = [hashlib.sha256(p.read_bytes()).hexdigest() for p in (self.core, self.gui)]
        self.assertEqual(self.invoke(0, "--expected-sha256", *hashes)["hashes"], "match")
        self.assertEqual(self.invoke(1, "--expected-sha256", *reversed(hashes))["hashes"], "mismatch")
        self.gui.write_bytes(self.gui.read_bytes() + b"changed")
        self.assertEqual(self.invoke(1, "--expected-sha256", *hashes)["hashes"], "mismatch")

    def test_proxy_never_inspected_by_default(self):
        proxy = self.root / "d3d12.dll"
        expected = self.invoke(0)
        self.assertNotIn("proxyHash", expected)
        proxy.write_bytes(b"ignored")

        def guard(method):
            def checked(path, *args, **kwargs):
                self.assertNotEqual(path, proxy)
                return method(path, *args, **kwargs)
            return checked

        with patch.object(Path, "lstat", guard(Path.lstat)), patch.object(Path, "stat", guard(Path.stat)), \
                patch.object(Path, "open", guard(Path.open)):
            self.assertEqual(self.invoke(0), expected)

    def test_opt_in_proxy_hash_distinguishes_same_size_bytes_without_a_stamp(self):
        proxy = self.root / "d3d12.dll"
        data = b"0" * 698879
        proxy.write_bytes(data + b"A")
        ref = hashlib.sha256(proxy.read_bytes()).hexdigest().upper()
        opt = ["--expected-proxy-sha256", ref]
        self.assertEqual(self.invoke(0, *opt)["proxyHash"], "match")
        hashes = [hashlib.sha256(p.read_bytes()).hexdigest() for p in (self.core, self.gui)]
        self.assertEqual(self.invoke(1, *opt, "--expected-sha256", *reversed(hashes))["hashes"], "mismatch")
        proxy.write_bytes(data + b"B")
        result = self.invoke(1, *opt, "--expected-sha256", *hashes)
        self.assertEqual((result["proxyHash"], result["hashes"]), ("mismatch", "match"))

    def test_requested_proxy_missing_invalid_or_redirected_is_unknown(self):
        flag = "--expected-proxy-sha256"
        with patch.object(Path, "lstat", side_effect=AssertionError):
            for ref in ("", "Private", "g" * 64, "0" * 65):
                self.assertEqual(self.invoke(2, flag, ref)["reason"], "invalid-sha256")
        proxy = self.root / "d3d12.dll"
        self.assertEqual(self.invoke(2, flag, "a" * 64)["proxyHash"], "unknown")
        for size in (0, 129):
            proxy.write_bytes(b"x" * size)
            with patch.dict(MAIN.__globals__, LIMIT=128), patch.object(Path, "open", side_effect=AssertionError):
                self.assertEqual(self.invoke(2, flag, "a" * 64)["reason"], "invalid-size")
        original = Path.lstat

        def redirected(path):
            if path == proxy:
                return SimpleNamespace(st_mode=stat.S_IFREG, st_file_attributes=stat.FILE_ATTRIBUTE_REPARSE_POINT)
            return original(path)

        with patch.object(Path, "lstat", redirected), patch.object(Path, "open", side_effect=AssertionError):
            self.assertEqual(self.invoke(2, flag, "a" * 64)["reason"], "redirected")

    def test_bad_reference_arguments_never_echo_input(self):
        self.invoke(2, commit="Private")
        self.invoke(2, "--expected-sha256", "a" * 64, "Private")
        self.invoke(2, "--expected-sha256", "a" * 64)
        self.invoke(2, root="Private")
        self.invoke(2, root=self.root / ".." / self.root.name)

    def test_conflicting_pins_cannot_be_shadowed_by_matching_ones(self):
        proxy = self.root / "d3d12.dll"
        proxy.write_bytes(b"proxy")
        core, gui, dll = (hashlib.sha256(p.read_bytes()).hexdigest() for p in (self.core, self.gui, proxy))
        for extra in (
            ("--expected-sha256", gui, core, "--expected-sha256", core, gui),
            ("--expected-proxy-sha256", "0" * 64, "--expected-proxy-sha256=" + dll),
        ):
            with self.subTest(extra[0]):
                result = self.invoke(2, *extra)
                self.assertEqual(result["reason"], "invalid-arguments")
                self.assertNotIn("core", result)

    def test_repeated_options_fail_before_file_checks(self):
        with patch.object(Path, "lstat", side_effect=AssertionError):
            for extra in (("--root", "Private"), ("--expected-commit", "b" * 40),
                          ("--expected-proxy-sha256", "a" * 64) * 2):
                with self.subTest(extra[0]):
                    self.assertEqual(self.invoke(2, *extra)["reason"], "invalid-arguments")

    def test_unavailable_or_ambiguous_not_reported_as_mismatch(self):
        self.gui.unlink()
        self.assertEqual(self.invoke(2)["pair"], "unknown")
        for content in (b"", b"MZno-id", STAMP, b"MZ" + STAMP + STAMP.replace(b"abc", b"fff")):
            self.gui.write_bytes(content)
            self.assertEqual(self.invoke(2)["source"], "unknown")

    def test_version_resource_is_not_a_stamp_and_truncation_is_unknown(self):
        # Incomplete PE resource bytes cannot substitute for a complete build ID.
        fragment = b"MZ" + "VS_VERSION_INFO".encode("utf-16-le") + b"\xbd\x04\xef"
        for suffix in (b"", STAMP[:-1], STAMP[:-6], STAMP.replace(b"abc", b"!bc")):
            self.gui.write_bytes(fragment + suffix)
            self.assertEqual(self.invoke(2)["reason"], "missing-stamp")

    def test_matching_utc_stamps_must_be_possible(self):
        for date in (b"20260229212345", b"20241232212345", b"20240229240000", b"20240229235960"):
            for path in (self.core, self.gui):
                path.write_bytes(b"MZ" + STAMP.replace(b"20261214212345", date))
            self.assertEqual(self.invoke(2)["reason"], "invalid-stamp")
        for path in (self.core, self.gui):
            path.write_bytes(b"MZ" + STAMP.replace(b"20261214", b"20240229"))
        self.assertEqual(self.invoke(0)["pair"], "matching-stamps")

    def test_same_length_rewrite_during_read_with_restored_mtime(self):
        refs = [hashlib.sha256(p.read_bytes()).hexdigest() for p in (self.core, self.gui)]
        self.check_rewrite(self.gui, "--expected-sha256", *refs)

    def test_proxy_rewrite_during_read_with_restored_mtime(self):
        proxy = self.root / "d3d12.dll"
        proxy.write_bytes(b"proxy" * 12)
        ref = hashlib.sha256(proxy.read_bytes()).hexdigest()
        result = self.check_rewrite(proxy, "--expected-proxy-sha256", ref)
        self.assertEqual(result["proxyHash"], "unknown")

    def check_rewrite(self, target, *args):
        initial = target.read_bytes()
        before = target.stat()

        class ChangingReader(io.FileIO):
            def read(self, size=-1):
                chunk = super().read(size)
                if self.tell() == 16 and chunk == initial[:16]:
                    with io.FileIO(target, "r+") as writer:
                        writer.seek(2)
                        writer.write(b"X")
                    os.utime(target, ns=(before.st_atime_ns, before.st_mtime_ns))
                return chunk

        original = Path.open

        def intercept(path, *args, **kwargs):
            return ChangingReader(path, "r") if path == target else original(path, *args, **kwargs)

        with patch.object(Path, "open", intercept), patch.dict(MAIN.__globals__, BLOCK=16):
            result = self.invoke(2, *args)
        self.assertEqual(result["reason"], "changed")
        self.assertNotIn("launcher", result)
        self.assertEqual(target.read_bytes(), initial[:2] + b"X" + initial[3:])
        return result

    def test_reject_size_before_open_and_reject_nomesh_marker(self):
        with patch.dict(MAIN.__globals__, LIMIT=8), patch.object(Path, "open", side_effect=AssertionError):
            self.assertEqual(self.invoke(2)["reason"], "invalid-size")
        (self.root / "nomesh-manifest.json").touch()
        self.assertEqual(self.invoke(2)["reason"], "nomesh-marker")

    def test_reparse_metadata_refused_before_open(self):
        item = SimpleNamespace(st_mode=stat.S_IFDIR, st_file_attributes=stat.FILE_ATTRIBUTE_REPARSE_POINT)
        with patch.object(Path, "lstat", return_value=item), patch.object(Path, "open", side_effect=AssertionError):
            self.assertEqual(self.invoke(2)["reason"], "redirected")

    def test_changed_handle_or_second_link_is_unknown(self):
        with patch.object(os.path, "samestat", return_value=False):
            self.assertEqual(self.invoke(2)["reason"], "changed")
        try:
            os.link(self.core, self.base / "alias.exe")
        except (OSError, NotImplementedError):
            self.skipTest("Local hard links unavailable")
        self.assertEqual(self.invoke(2)["reason"], "not-single-file")

    def test_linked_parent_and_file(self):
        link = self.base / "alias"
        try:
            link.symlink_to(self.root, target_is_directory=True)
        except (OSError, NotImplementedError):
            self.skipTest("Local symlinks unavailable")
        self.assertEqual(self.invoke(2, root=link / "child")["reason"], "redirected")
        self.gui.unlink()
        self.gui.symlink_to(self.core)
        self.assertEqual(self.invoke(2)["reason"], "redirected")


if __name__ == "__main__":
    unittest.main()
