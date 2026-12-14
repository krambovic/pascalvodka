"""Compare two local MeshEmu build stamps, not signatures, PE validity or launch readiness.

Run from a trusted checkout against a stationary, trusted local directory:
  python -I -B scripts/portable-report.py --root ABSOLUTE_FOLDER --expected-commit FULL_SHA
Optionally add --expected-sha256 CORE_SHA256 LAUNCHER_SHA256 from a trusted build.
Only --expected-proxy-sha256 HEX compares the adjacent d3d12.dll to that
trusted digest (proxyHash in the report). It checks bytes, not DLL validity.
Supply each option at most once. Repeated options fail before file checks.
Each file is read twice (128 MiB per file per pass). This tests consistency,
not an atomic snapshot of the pair or protection against concurrent writers.
Exit 0: stamps agree with the commit prefix and any supplied hashes match;
1: mismatch; 2: unknown/unavailable. A prefix alone cannot establish provenance.
"""

import argparse
import hashlib
import json
import os
import re
import stat
from datetime import datetime
from pathlib import Path


LIMIT = 128 * 1024 * 1024  # Same per-file ceiling as the release updater.
BLOCK = 1024 * 1024
STAMP = re.compile(rb"VODKA-BUILD-ID:([0-9a-f]{12}-[0-9]{14});")
OVERLAP = len(b"VODKA-BUILD-ID:aaaaaaaaaaaa-20000101000000;") - 1


class Unknown(Exception):
    """Only fixed, path-free reason codes may leave the checker."""


class Parser(argparse.ArgumentParser):
    def error(self, message):
        raise Unknown("invalid-arguments")


class Once(argparse.Action):
    def __call__(self, parser, namespace, values, option_string=None):
        # Never let a later argument silently replace the target or a trusted pin.
        if getattr(namespace, self.dest, None) is not None:
            raise Unknown("invalid-arguments")
        setattr(namespace, self.dest, values)


def checked_stat(path, directory=False):
    item = path.lstat()
    if stat.S_ISLNK(item.st_mode) or getattr(item, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT:
        raise Unknown("redirected")
    if directory:
        if not stat.S_ISDIR(item.st_mode):
            raise Unknown("not-directory")
    elif not stat.S_ISREG(item.st_mode) or item.st_nlink != 1:
        raise Unknown("not-single-file")
    elif not 0 < item.st_size <= LIMIT:
        raise Unknown("invalid-size")
    return item


def snapshot(root, check_proxy):
    # Inspect components before children. No recursive scan, profile, cache
    # or manifest reads. These metadata checks are not a sandbox against races.
    if not root.is_absolute() or ".." in root.parts or root.anchor == "//":
        raise Unknown("invalid-root")
    if os.name == "nt" and (not re.fullmatch("[A-Za-z]:", root.drive)
                           or any(":" in part or part.endswith((" ", ".")) for part in root.parts[1:])):
        raise Unknown("invalid-root")
    for directory in (*reversed(root.parents), root):
        checked_stat(directory, directory=True)
    try:
        (root / "nomesh-manifest.json").lstat()
    except FileNotFoundError:
        pass
    else:
        raise Unknown("nomesh-marker")
    names = ("vodka.exe", "vodka-launcher.exe")
    if check_proxy:
        names += ("d3d12.dll",)
    return tuple(checked_stat(root / name) for name in names)


def blocks(stream, remaining):
    while remaining:
        chunk = stream.read(min(BLOCK, remaining))
        if not chunk:
            raise Unknown("changed")
        remaining -= len(chunk)
        yield chunk
    if stream.read(1):
        raise Unknown("changed")


def inspect_file(path, before, *, hash_only=False):
    digest = hashlib.sha256()
    stamp = None
    carry = b""
    with path.open("rb", buffering=0) as stream:
        opened = os.fstat(stream.fileno())
        if not os.path.samestat(before, opened) or opened.st_size != before.st_size:
            raise Unknown("changed")
        for chunk in blocks(stream, before.st_size):
            digest.update(chunk)
            if hash_only:
                continue
            if not carry and not chunk.startswith(b"MZ"):
                raise Unknown("missing-mz")
            window = carry + chunk
            for match in STAMP.finditer(window):
                found = match[1].decode("ascii")
                if stamp is not None and found != stamp:
                    raise Unknown("conflicting-stamps")
                stamp = found
            carry = window[-OVERLAP:]
        if not hash_only:
            if stamp is None:
                raise Unknown("missing-stamp")
            try:
                datetime.strptime(stamp[13:], "%Y%m%d%H%M%S")
            except ValueError:
                raise Unknown("invalid-stamp") from None

        # Re-read the same handle: an in-place edit can retain size and mtime.
        # Detect inconsistent reads, not a change after the observation ends.
        stream.seek(0)
        repeat = hashlib.sha256()
        for chunk in blocks(stream, before.st_size):
            repeat.update(chunk)
        if repeat.digest() != digest.digest():
            raise Unknown("changed")
    return {"buildId": stamp, "sha256": digest.hexdigest()}


def report(args):
    if not re.fullmatch("[0-9a-fA-F]{40}", args.expected_commit):
        raise Unknown("invalid-commit")
    expected = args.expected_sha256
    proxy_ref = args.expected_proxy_sha256
    check_proxy = proxy_ref is not None
    references = (expected or []) + ([proxy_ref] if check_proxy else [])
    if any(not re.fullmatch("[0-9a-fA-F]{64}", value) for value in references):
        raise Unknown("invalid-sha256")
    root = Path(args.root)
    before = snapshot(root, check_proxy)
    core = inspect_file(root / "vodka.exe", before[0])
    launcher = inspect_file(root / "vodka-launcher.exe", before[1])
    if check_proxy:
        proxy = inspect_file(root / "d3d12.dll", before[2], hash_only=True)
    for old, new in zip(before, snapshot(root, check_proxy)):
        if (not os.path.samestat(old, new) or old.st_size != new.st_size
                or old.st_mtime_ns != new.st_mtime_ns):
            raise Unknown("changed")
    commit = args.expected_commit.lower()
    pair = core["buildId"] == launcher["buildId"]
    source = "unknown"
    if pair:
        source = "prefix-match" if core["buildId"][:12] == commit[:12] else "prefix-mismatch"
    hashes = "not-checked"
    if expected:
        actual = [core["sha256"], launcher["sha256"]]
        hashes = "match" if actual == [v.lower() for v in expected] else "mismatch"
    result = {"expectedCommit": commit, "core": core, "launcher": launcher,
              "pair": "matching-stamps" if pair else "stamp-mismatch", "source": source, "hashes": hashes}
    if check_proxy:
        result["proxyHash"] = "match" if proxy["sha256"] == proxy_ref.lower() else "mismatch"
    return result


def main(argv=None):
    parser = Parser(prog="portable-report.py", description=__doc__, allow_abbrev=False)
    parser.add_argument("--root", action=Once, required=True)
    parser.add_argument("--expected-commit", action=Once, required=True)
    parser.add_argument("--expected-sha256", action=Once, nargs=2, metavar=("CORE", "LAUNCHER"))
    parser.add_argument("--expected-proxy-sha256", action=Once, metavar="HEX")
    args = None
    try:
        args = parser.parse_args(argv)
        result = report(args)
        code = 0 if (result["source"] == "prefix-match" and result["hashes"] != "mismatch"
                     and result.get("proxyHash") != "mismatch") else 1
    except (Unknown, OSError, ValueError, OverflowError) as exc:
        reason = str(exc) if isinstance(exc, Unknown) else "unavailable"
        result = {"pair": "unknown", "source": "unknown", "hashes": "not-checked", "reason": reason}
        if args is not None and args.expected_proxy_sha256 is not None:
            result["proxyHash"] = "unknown"
        code = 2
    print(json.dumps({"schema": 1, "scope": "build-stamps-and-hashes-only", **result}))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
