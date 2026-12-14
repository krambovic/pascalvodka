"""Compare two local MeshEmu build stamps, not signatures, PE validity or launch readiness.

Run from a trusted checkout against a stationary, trusted local directory:
  python -I -B scripts/portable-report.py --root ABSOLUTE_FOLDER --expected-commit FULL_SHA
Optionally add --expected-sha256 CORE_SHA256 LAUNCHER_SHA256 from a trusted build.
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


def snapshot(root):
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
    return tuple(checked_stat(root / name) for name in ("vodka.exe", "vodka-launcher.exe"))


def blocks(stream, remaining):
    while remaining:
        chunk = stream.read(min(BLOCK, remaining))
        if not chunk:
            raise Unknown("changed")
        remaining -= len(chunk)
        yield chunk
    if stream.read(1):
        raise Unknown("changed")


def inspect_exe(path, before):
    digest = hashlib.sha256()
    stamp = None
    carry = b""
    with path.open("rb", buffering=0) as stream:
        opened = os.fstat(stream.fileno())
        if not os.path.samestat(before, opened) or opened.st_size != before.st_size:
            raise Unknown("changed")
        for chunk in blocks(stream, before.st_size):
            if not carry and not chunk.startswith(b"MZ"):
                raise Unknown("missing-mz")
            digest.update(chunk)
            window = carry + chunk
            for match in STAMP.finditer(window):
                found = match[1].decode("ascii")
                if stamp is not None and found != stamp:
                    raise Unknown("conflicting-stamps")
                stamp = found
            carry = window[-OVERLAP:]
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
    if expected and any(not re.fullmatch("[0-9a-fA-F]{64}", value) for value in expected):
        raise Unknown("invalid-sha256")
    root = Path(args.root)
    before = snapshot(root)
    core = inspect_exe(root / "vodka.exe", before[0])
    launcher = inspect_exe(root / "vodka-launcher.exe", before[1])
    for old, new in zip(before, snapshot(root)):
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
    return {"expectedCommit": commit, "core": core, "launcher": launcher,
            "pair": "matching-stamps" if pair else "stamp-mismatch", "source": source, "hashes": hashes}


def main(argv=None):
    parser = Parser(prog="portable-report.py", description=__doc__, allow_abbrev=False)
    parser.add_argument("--root", required=True)
    parser.add_argument("--expected-commit", required=True)
    parser.add_argument("--expected-sha256", nargs=2, metavar=("CORE", "LAUNCHER"))
    try:
        result = report(parser.parse_args(argv))
        code = 0 if result["source"] == "prefix-match" and result["hashes"] != "mismatch" else 1
    except (Unknown, OSError, ValueError, OverflowError) as exc:
        reason = str(exc) if isinstance(exc, Unknown) else "unavailable"
        result = {"pair": "unknown", "source": "unknown", "hashes": "not-checked", "reason": reason}
        code = 2
    print(json.dumps({"schema": 1, "scope": "build-stamps-and-hashes-only", **result}))
    return code


if __name__ == "__main__":
    raise SystemExit(main())
