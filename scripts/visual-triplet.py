#!/usr/bin/env python3
"""Compare supplied three-frame clips offline. See visual-triplet.md."""
from argparse import ArgumentParser, RawDescriptionHelpFormatter
from array import array
from pathlib import Path
import hashlib
import json
import math
import re
import sys

EVENTS = ("before", "at", "after")
ROIS = ("old", "new", "control")
STAGES = {
    "linear-post-bound": "r11g11b10-le",
    "final-scene": "p6-srgb8",
    "final-composited": "p6-srgb8",
}
MAX_SIDE = 4096
MAX_PIXELS = 4096 * 2304
MAX_ROI = 262144
MANIFEST_LIMIT = 65536
PPM_HEAD_LIMIT = 4096
WS = b" \t\r\n\v\f"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def object_keys(value, keys, label):
    require(type(value) is dict and value.keys() == set(keys), f"{label}: wrong fields")


def json_unique(pairs):
    out = {}
    for key, value in pairs:
        require(key not in out, f"duplicate JSON field: {key}")
        out[key] = value
    return out


def bounded_read(path, limit):
    require(path.is_file() and path.stat().st_size <= limit, "file missing or too large")
    with path.open("rb") as stream:
        data = stream.read(limit + 1)
    require(len(data) <= limit, "file too large")
    return data


def positive_size(pair, label):
    require(type(pair) is list and len(pair) == 2 and
            all(type(n) is int and 0 < n <= MAX_SIDE for n in pair) and
            pair[0] * pair[1] <= MAX_PIXELS, f"{label}: invalid dimensions")
    return pair


def tagged(value, label):
    require(isinstance(value, str) and 0 < len(value) <= 256 and
            value == value.strip() and value.isprintable(), f"{label}: invalid label")


def parse_manifest(path):
    return validate_manifest(json.loads(bounded_read(path, MANIFEST_LIMIT), object_pairs_hook=json_unique))


def validate_manifest(value):
    object_keys(value, ("schema", "build", "case", "profile", "route", "camera",
                        "render_size", "framegen", "sampling", "source", "frames",
                        "regions", "variant"), "manifest")
    require(type(value["schema"]) is int and value["schema"] == 1, "unsupported schema")
    require(isinstance(value["build"], str) and re.fullmatch(r"[a-f0-9]{40}", value["build"])
            is not None, "build must be a full lowercase Git SHA")
    for tag in ("case", "profile", "route", "camera", "variant"):
        tagged(value[tag], tag)
    positive_size(value["render_size"], "render_size")
    require(value["framegen"] == "off", "framegen must be off")
    sampling = value["sampling"]
    object_keys(sampling, ("basis", "clock_id"), "sampling")
    require(sampling["basis"] == "guest-base-present", "need guest base presents")
    tagged(sampling["clock_id"], "sampling clock ID")
    source = value["source"]
    object_keys(source, ("stage", "id", "version", "size", "mip"), "source")
    tagged(source["stage"], "source stage")
    require(source["stage"] in STAGES, "unsupported source stage")
    for key in ("id", "version"):
        tagged(source[key], f"source {key}")
    width, height = positive_size(source["size"], "source size")
    mip = source["mip"]
    require(type(mip) is int and 0 <= mip <= 15 and
            (mip == 0 or source["stage"] == "linear-post-bound"), "invalid source mip")

    regions = value["regions"]
    object_keys(regions, ROIS, "regions")
    area = 0
    for i, name in enumerate(ROIS):
        box = regions[name]
        require(type(box) is list and len(box) == 4 and
                all(type(n) is int for n in box), f"invalid ROI {name}")
        x, y, w, h = box
        require(0 <= x and 0 <= y and 0 < w <= width - x and
                0 < h <= height - y, f"ROI outside frame: {name}")
        area += w * h
        for other in ROIS[:i]:
            X, Y, W, H = regions[other]
            require(x + w <= X or X + W <= x or y + h <= Y or Y + H <= y,
                    f"ROI overlap: {name}, {other}")
    require(area <= MAX_ROI, "ROIs too large for a local triplet")

    frames = value["frames"]
    require(type(frames) is list and len(frames) == len(EVENTS), "need exactly three records")
    previous, seen = None, set()
    for frame, event in zip(frames, EVENTS):
        object_keys(frame, ("event", "frame", "file", "relative_us"), "frame")
        require(frame["event"] == event, "frame order must be before, at, after")
        ordinal = frame["frame"]
        require(type(ordinal) is int and ordinal > 0 and
                (previous is None or ordinal == previous + 1), "frames must be consecutive")
        previous = ordinal
        offset = frame["relative_us"]
        require(type(offset) is int and
                ((event == "before" and -1_000_000_000 <= offset < 0) or
                 (event == "at" and offset == 0) or
                 (event == "after" and 0 < offset <= 1_000_000_000)),
                "relative_us must be negative before, zero at, and positive after")
        name = frame["file"]
        tagged(name, "frame file")
        require(not any(c in name for c in "/\\:") and name not in {".", ".."} and
                name not in seen, "frames must use distinct file basenames in manifest folder")
        seen.add(name)
    return value


def ppm_pixels(data, w, h):
    require(data.startswith(b"P6"), "PPM magic must begin at byte zero")
    # Read exactly three plane-header tokens and maxval. Pixel data can start
    # with a newline or '#'; it must never be treated as a comment/whitespace.
    i, end, tokens = 0, len(data) - 3 * w * h, []
    require(0 < end <= PPM_HEAD_LIMIT, "invalid P6 size or header")
    while len(tokens) < 4:
        while i < end:
            if data[i] in WS:
                i += 1
            elif data[i] == 35:
                lf = data.find(b"\n", i, end)
                require(lf >= 0, "unfinished PPM comment")
                i = lf + 1
            else:
                break
        start = i
        while i < end and data[i] not in WS and data[i] != 35:
            i += 1
        require(i > start, "incomplete PPM header")
        tokens.append(data[start:i])
    require(tokens[0] == b"P6" and all(0 < len(x) <= 6 and x.isdigit()
                                      for x in tokens[1:]), "need P6 RGB8")
    require([int(x) for x in tokens[1:]] == [w, h, 255], "P6 shape or maxval mismatch")
    # A CRLF is parsed before the pixel length is checked. Otherwise one
    # truncated byte could make CRLF look like a bare CR and shift RGB.
    sep = 2 if data[i:i+2] == b"\r\n" else 1
    require((sep == 2 or data[i:i+1] == b"\n") and i + sep == end,
            "PPM must have LF/CRLF after maxval and exactly the declared pixel payload")
    return memoryview(data)[end:]


def uf_table(nbits):
    v = []
    for code in range(32 << nbits):
        e, m = code >> nbits, code & ((1 << nbits) - 1)
        if e == 31:
            v.append(math.inf if m == 0 else math.nan)
        else:
            v.append(math.ldexp(m if e == 0 else (1 << nbits) + m,
                                (1 if e == 0 else e) - 15 - nbits))
    return v


UF11, UF10 = uf_table(6), uf_table(5)


def data_reader(format, data, w, h):
    n = w * h
    if format == "p6-srgb8":
        pixels = ppm_pixels(data, w, h)
        mean = [sum(pixels[c::3]) / (n * 255) for c in range(3)]
        return mean, lambda i: (pixels[3*i], pixels[3*i+1], pixels[3*i+2])
    require(len(data) == 4 * n, "raw needs tightly packed 4-byte pixels")
    words = array("I")
    require(words.itemsize == 4, "host does not have 32-bit array('I')")
    words.frombytes(data)
    if sys.byteorder != "little":
        words.byteswap()
    r = g = b = 0.
    lut11, lut10 = UF11, UF10
    for code in words:
        r += lut11[code & 2047]
        g += lut11[(code >> 11) & 2047]
        b += lut10[code >> 22]
    require(all(math.isfinite(x) for x in (r, g, b)), "non-finite raw pixels")
    def at(i):
        code = words[i]
        return lut11[code & 2047], lut11[(code >> 11) & 2047], lut10[code >> 22]
    return [r / n, g / n, b / n], at


def load_triplet(path, manifest):
    w, h = manifest["source"]["size"]
    fmt = STAGES[manifest["source"]["stage"]]
    root = path.resolve().parent
    resolved_files = set()
    def read(name):
        file = (root / name).resolve(strict=True)
        require(file.parent == root and file not in resolved_files,
                "frame path escapes folder or reuses same file")
        resolved_files.add(file)
        return bounded_read(file, w*h*4 if fmt == "r11g11b10-le" else w*h*3 + PPM_HEAD_LIMIT)
    return decode_triplet(manifest, read)


def decode_triplet(manifest, read):
    source = manifest["source"]
    w, h = source["size"]
    fmt = STAGES[source["stage"]]
    triplet = []
    for f in manifest["frames"]:
        try:
            data = read(f["file"])
            mean, rgb_at = data_reader(fmt, data, w, h)
            rois = {}
            for name in ROIS:
                x, y, rw, rh = manifest["regions"][name]
                rois[name] = array("d", (v for yy in range(y, y+rh) for xx in range(x, x+rw)
                                         for v in rgb_at(yy*w + xx)))
        except (ValueError, OSError) as exc:
            raise ValueError(f"{manifest['variant']}/{f['event']}: {exc}") from exc
        meta = {**f, "sha256": hashlib.sha256(data).hexdigest(), "mean_rgb": mean}
        triplet.append((meta, rois))
    return triplet


def avg_rgb(components, divisor):
    n = len(components) // 3
    return [math.fsum(components[c::3]) / (n * divisor) for c in range(3)]


def compare(a_path, b_path, pixel_tol=0., step_tol=0., time_tol_us=0):
    require(all(math.isfinite(t) and t >= 0 for t in (pixel_tol, step_tol)), "invalid tolerance")
    require(type(time_tol_us) is int and 0 <= time_tol_us <= 1_000_000, "invalid time tolerance")
    a, b = parse_manifest(a_path), parse_manifest(b_path)
    for key in ("build", "case", "profile", "route", "camera", "render_size",
                "framegen", "sampling", "source", "regions"):
        require(a[key] == b[key], f"unmatched metadata: {key}")
    times = [abs(af["relative_us"] - bf["relative_us"])
             for af, bf in zip(a["frames"], b["frames"])]
    require(max(times) <= time_tol_us, "unmatched relative frame timing")
    aa, bb = load_triplet(a_path, a), load_triplet(b_path, b)
    divisor = 1 if STAGES[a["source"]["stage"]] == "r11g11b10-le" else 255
    report = {
        "status": "PASS", "provenance": "operator declarations; not independently verified",
        "scope": "three selected regions only",
        **{key: a[key] for key in ("build", "case", "profile", "route", "camera",
                                  "render_size", "framegen", "source", "sampling")},
        "pixel_tol": pixel_tol, "step_tol": step_tol, "time_tol_us": time_tol_us,
        "relative_time_error_us": times,
        "baseline": {"variant": a["variant"], "frames": [meta for meta, _ in aa]},
        "candidate": {"variant": b["variant"], "frames": [meta for meta, _ in bb]},
        "global_max_mean_delta": [max(abs(x-y) for x, y in zip(am["mean_rgb"], bm["mean_rgb"]))
                                  for (am, _), (bm, _) in zip(aa, bb)],
        "regions": {},
    }
    for name in ROIS:
        av, bv = [r[name] for _, r in aa], [r[name] for _, r in bb]
        pixel_max, pixels_over = [], []
        for avf, bvf in zip(av, bv):
            errors = [abs(x-y) / divisor for x, y in zip(avf, bvf)]
            pixel_max.append(max(errors))
            pixels_over.append(sum(max(errors[k:k+3]) > pixel_tol for k in range(0, len(errors), 3)))
        step_max = [max(abs((a1-a0)-(b1-b0)) for a0, a1, b0, b1 in
                        zip(av[i-1], av[i], bv[i-1], bv[i])) / divisor for i in (1, 2)]
        if any(pixels_over) or max(step_max) > step_tol:
            report["status"] = "FAIL"
        report["regions"][name] = {
            "xywh": a["regions"][name], "max_pixel_delta_before_at_after": pixel_max,
            "pixels_over_tolerance_before_at_after": pixels_over,
            "max_step_error_into_at_and_after": step_max,
            "baseline_mean_rgb_before_at_after": [avg_rgb(a, divisor) for a in av],
            "candidate_mean_rgb_before_at_after": [avg_rgb(b, divisor) for b in bv],
        }
    return report


def template():
    return {
        "schema": 1, "build": "6151e2fd4f0e4120e736c92559506973d05a4393",
        "case": "example-turn-01", "profile": "example-balanced-auto-exposure-off",
        "route": "example-fixed checkpoint and matched warm-up",
        "camera": "example-fixed pan, time of day and angle",
        "render_size": [1120, 624], "framegen": "off", "variant": "A",
        "sampling": {"basis": "guest-base-present", "clock_id": "example-event-relative-trace-v1"},
        "source": {"stage": "final-scene", "id": "primary-scene-capture",
                   "version": "example-export-srgb-v1", "mip": 0, "size": [1920, 1080]},
        "frames": [{"frame": 100+i, "file": f"frame-{100+i}.ppm", "event": event,
                    "relative_us": (i - 1) * 83333} for i, event in enumerate(EVENTS)],
        "regions": {"old": [500, 300, 20, 20], "new": [550, 300, 20, 20],
                    "control": [200, 300, 20, 20]},
    }


def main():
    parser = ArgumentParser(description=__doc__, formatter_class=RawDescriptionHelpFormatter)
    sub = parser.add_subparsers(dest="cmd", required=True)
    sub.add_parser("template", help="print a fill-in manifest")
    p = sub.add_parser("compare", help="compare two three-frame manifests")
    p.add_argument("baseline", type=Path)
    p.add_argument("candidate", type=Path)
    p.add_argument("--pixel-tol", type=float, default=0.)
    p.add_argument("--step-tol", type=float, default=0.)
    p.add_argument("--time-tol-us", type=int, default=0)
    args = parser.parse_args()
    try:
        if args.cmd == "template":
            result = template()
        else:
            result = compare(args.baseline, args.candidate, args.pixel_tol, args.step_tol,
                             args.time_tol_us)
        print(json.dumps(result, indent=2, allow_nan=False))
        return 1 if result.get("status") == "FAIL" else 0
    except (ValueError, OSError, RecursionError) as exc:
        print(json.dumps({"status": "INVALID", "reason": str(exc)}, allow_nan=False))
        return 2


if __name__ == "__main__":
    sys.exit(main())
