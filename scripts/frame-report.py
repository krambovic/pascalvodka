"""Summarize launcher logs locally. No game files or network required.

host_snapshot_*_fps and draw counts sample the final short host interval, not a route ID.
*_window_fps use frames divided by duration for each full window. On older logs
without complete timing coverage these three columns are blank; use the explicit
host snapshot columns for the previous short-interval readings.
Generation names the configured provider. shown_fps includes reported extra
pictures. Older XeSS windows and incomplete reports leave this field blank.
Base FPS requires timings for every window; tails require every raw interval.
"""

# P50, worst interval and draw context adapted from PascalVODKA's bench.ps1
# (CheatoOfficial/pascalvodka, GPL-3.0-or-later like this fork):
# https://github.com/CheatoOfficial/pascalvodka/commit/75b0f2e417ea0f0820ca7ca9b30b4c6bc0279ba4

import argparse
import csv
import math
import re
import statistics
import sys
from pathlib import Path


def percentile(sorted_values, fraction):
    if sorted_values:
        # Match Meter::intervals_line: Rust rounds half indices up, Python to even.
        return sorted_values[math.floor((len(sorted_values) - 1) * fraction + 0.5)]


def report(rows):
    for (run, render, output, generator), windows in rows.items():
        snapshots = sorted(w["fps"] for w in windows)
        draws = [w["draws"] for w in windows]
        totals = [w["timing"] for w in windows if "timing" in w]
        raw_windows = sum("intervals" in w for w in windows)
        result = dict(run=run, render=render, output=output, generation=generator,
                      windows=len(windows), median_window_fps=None,
                      min_window_fps=None, max_window_fps=None)
        if len(totals) == len(windows):
            rates = [n * 1_000_000 / us for n, us in totals]
            result.update(median_window_fps=round(statistics.median(rates), 2),
                          min_window_fps=round(min(rates), 2), max_window_fps=round(max(rates), 2))
            frames = sum(n for n, _ in totals)
            elapsed_us = sum(us for _, us in totals)
            # Convert to seconds for display only. Using a floating-point seconds
            # denominator can round the same one-window rate in opposite directions.
            result.update(seconds=round(elapsed_us / 1e6, 2), frames=frames,
                          base_fps=round(frames * 1_000_000 / elapsed_us, 2))
            if raw_windows == len(windows) and all("shown" in w for w in windows):
                shown = sum(w["shown"] for w in windows)
                result["shown_fps"] = round(shown * 1_000_000 / elapsed_us, 2)
        if raw_windows == len(windows):
            samples = sorted(t for w in windows for t in w["intervals"])
            result.update(p50_ms=percentile(samples, .50) / 1000,
                          max_ms=samples[-1] / 1000,
                          p95_ms=percentile(samples, .95) / 1000,
                          p99_ms=percentile(samples, .99) / 1000,
                          over_100ms=sum(t > 100000 for t in samples))
            if len(samples) >= 100:
                tail = samples[-math.ceil(len(samples) / 100):]
                result["low_1pct_fps"] = round(1e6 / statistics.mean(tail), 2)
        for key in ("gpu_busy", "cpu", "system_cpu", "thread", "resident_mb", "free_mb",
                    "commit_mb", "vram_mb", "budget_mb", "mesh_ms", "draw_ms", "dispatch_ms"):
            values = [w[key] for w in windows if key in w]
            if values:
                result["median_" + key] = round(statistics.median(values), 2)
        waited = [w for w in windows if w.get("intervals") and "pso_wait_us" in w]
        if waited:
            result["pso_worker_ms_per_frame"] = round(
                sum(w["pso_wait_us"] for w in waited) / sum(len(w["intervals"]) for w in waited) / 1000, 4)
        batches = [w["batch"] for w in windows if "batch" in w]
        if batches:
            count = sum(b["batches"] for b in batches)
            slots = sum(b["slots"] for b in batches)
            jobs = sum(b["jobs"] for b in batches)
            result.update(mesh_batches=count, mesh_jobs=jobs,
                          mesh_full_batches=sum(b["full"] for b in batches),
                          gpu_marks_missed=sum(b["missed"] for b in batches))
            if count and slots:
                result.update(mesh_jobs_per_batch=round(jobs / count, 2),
                              mesh_fill_pct=round(100 * jobs / slots, 2))
            # A full timestamp heap may leave the last zone open until list close.
            times = [b["conversion_ms"] for b in batches if b["conversions"] and not b["missed"]]
            if times:
                result["median_mesh_conversion_ms"] = round(statistics.median(times), 4)
        result.update(raw_windows=raw_windows, timed_windows=len(totals),
                      min_draws_snapshot=min(draws), median_draws_snapshot=statistics.median(draws),
                      max_draws_snapshot=max(draws),
                      host_snapshot_median_fps=statistics.median(snapshots),
                      host_snapshot_min_fps=snapshots[0], host_snapshot_max_fps=snapshots[-1])
        yield result


# Only accept keys emitted by Meter::profile_window. In particular a scalar
# named "timing" or "intervals" must not masquerade as our validated values.
COUNTER_FIELDS = {"shown", "pso_wait_us", "resident_mb", "free_mb", "commit_mb", "vram_mb", "budget_mb"}


# Meter::frame logs an integer or one decimal for short host readings and an
# integral draw count. A host headline is a boundary even when malformed.
HOST = re.compile(r"(?:^|\s)(?:larp_gpu::)?host:\s*(.*)")
HEADLINE = re.compile(r"([0-9]{1,10}(?:\.[0-9])?) fps, [0-9]{1,20}(?:\.[0-9])? ms/frame"
                      r"(?: \([^()\r\n]*\))?, ([0-9]{1,20}) draws/frame\b")


# Output::note writes "[launcher] <kind> <U+2022> <executable>".
# "Play stopped ..." and "Play ended ..." close a run; they never start one.
PLAY_START = re.compile(r"\[launcher\] Play \u2022 \S[^\r\n]*")
PLAY_END = re.compile(r"\[launcher\] (?:Play(?: |$)|Game stopped(?: |$)|"
                      r"(?:Prepare Shaders|NVIDIA Shader Profile) \u2022 \S)")
COLOR = re.compile(r"\x1b\[[0-9;]*m")
LAUNCHER_COPY = re.compile(r"\[(?:[01][0-9]|2[0-3]):[0-5][0-9]:[0-5][0-9]\] \[(?:launcher|stdout|stderr)\] ")



METER_MS = r"([0-9]{1,7}\.[0-9])"
METER_RANKS = re.compile(
    rf"times between presents over [0-9]+ frames: shortest {METER_MS} ms"
    rf"(?:, median {METER_MS}, 95th percentile {METER_MS}, 99th {METER_MS}, "
    rf"longest {METER_MS}; change from one to the next: median {METER_MS} ms, "
    rf"95th percentile {METER_MS}, largest {METER_MS})?; total interval [0-9]+ us$"
)


def meter_sample_matches(line, samples):
    # Old summary-only spellings do not publish ranks we can cross-check.
    if not re.search(r" frames: shortest\b", line):
        return True
    match = METER_RANKS.search(line.rstrip("\r\n"))
    if not match:
        return False

    def rank(values, pct):
        # Rust's positive rounding of (len - 1) * pct / 100.
        return values[((len(values) - 1) * pct + 50) // 100]

    expected = [min(samples)]
    if match[2] is not None:
        if len(samples) < 2:
            return False
        times = sorted(samples)
        changes = sorted(abs(b - a) for a, b in zip(samples, samples[1:]))
        expected.extend([rank(times, 50), rank(times, 95), rank(times, 99), times[-1],
                         rank(changes, 50), rank(changes, 95), changes[-1]])
    return all(abs(us - 100 * int(text.replace(".", ""))) <= 50
               for us, text in zip(expected, match.groups()))


def parse(lines, min_draws):
    rows = {}
    run = 0
    active = wrapped = False
    for line in lines:
        if "\x1b" in line:
            line = COLOR.sub("", line)
        if LAUNCHER_COPY.match(line):
            raise ValueError("Launcher Copy text is not a raw log. Use the original launcher log file.")
        if line.startswith("[launcher]"):
            wrapped = True
            if PLAY_START.fullmatch(line.rstrip("\r\n")):
                active = True
                run += 1
                render = output = generator = "unknown"
                pending = {}
                current = None
            elif PLAY_END.match(line):
                active = False
            continue
        if not active:
            continue
        if match := re.search(r"max_render=(\d+x\d+) max_upscale=(\d+x\d+)", line):
            render, output = match.groups()
        if "XeSS frame generation: its swap chain presents" in line:
            match = re.search(r"\bmultiplier=([2-4])\b", line)
            generator = f"XeSS {match[1]}x" if match else "XeSS pending"
        elif match := re.search(r"XeSS frame generation: generating\s+shown=([2-4])\b", line):
            generator = f"XeSS {match[1]}x"
        elif match := re.search(r"(\w+) frame generation: on, .*?\((\d+x)\)", line):
            generator = " ".join(match.groups())
        elif "frame generation: off" in line or (generator == "unknown" and "frame generation off at the start" in line):
            generator = "off"
        if "frame sample " in line:
            # Rust Debug may print a small CPU percentage in scientific notation.
            # Require both parentheses on Some(...) and bound tokens before conversion.
            fields = re.findall(r"\b([a-z_]+)=(Some\()?([0-9]{1,20}(?:\.[0-9]{1,20})?"
                                r"(?:[eE][+-]?[0-9]{1,3})?)(?(2)\))(?=\s|,|$)", line)
            pending = {}
            for key, _, value in fields:
                if key in ("cpu", "system_cpu", "thread", "gpu_busy"):
                    number = float(value)
                    if math.isfinite(number):
                        pending[key] = number
                elif key in COUNTER_FIELDS and value.isdigit() and int(value) < 2**64:
                    pending[key] = int(value)
            markers = re.findall(r"\bshown_complete=([^\s,]*)", line)
            if (markers or generator.startswith("XeSS ")) and markers != ["true"]:
                pending.pop("shown", None)
            # Bound each token before conversion: intervals are u32 microseconds.
            if match := re.search(r"\bintervals_us=\[([0-9]{1,10}(?:, *[0-9]{1,10})*)\]", line):
                intervals = list(map(int, match[1].split(",")))
                if min(intervals) > 0 and max(intervals) < 2**32:
                    pending["intervals"] = intervals
                    pending["timing"] = len(intervals), sum(intervals)
        if "times between presents over " in line and "total interval" in line:
            # An explicitly invalid total cannot be rescued by a pending raw sample.
            match = re.search(r"times between presents over ([1-9][0-9]{0,19}) frames: "
                              r".*total interval ([1-9][0-9]{0,19}) us\b", line)
            timing = tuple(map(int, match.groups())) if match else None
            if not timing or max(timing) >= 2**64:
                pending.pop("intervals", None)
                pending.pop("timing", None)
            else:
                samples = pending.get("intervals")
                if timing != pending.get("timing") or (
                    samples and not meter_sample_matches(line, samples)
                ):
                    pending.pop("intervals", None)
                    pending.pop("shown", None)
                pending["timing"] = timing
        host = HOST.search(line)
        if host and any(marker in host[1] for marker in (" fps,", "ms/frame", "draws/frame")):
            current = None
            match = HEADLINE.match(host[1])
            if match and float(match[1]) <= 2**32 - 1 and min_draws <= int(match[2]) < 2**64:
                current = dict(pending, fps=float(match[1]), draws=int(match[2]))
                rows.setdefault((run, render, output, generator), []).append(current)
            pending = {}
        if current is not None and "LARP_CARD_TIMES" in line:
            match = re.search(r"mesh-shader draws ([\d.]+), other draws ([\d.]+), dispatches ([\d.]+)", line)
            if match:
                current.update(zip(("mesh_ms", "draw_ms", "dispatch_ms"), map(float, match.groups())))
        if current is not None and "mesh batch sample " in line:
            fields = dict(re.findall(r"\b(\w+)=(\d+(?:\.\d+)?)\b", line))
            keys = ("batches", "jobs", "slots", "full", "conversions", "missed")
            if "conversion_ms" in fields and all(fields.get(k, "").isdigit() for k in keys):
                current["batch"] = {k: int(fields[k]) for k in keys}
                current["batch"]["conversion_ms"] = float(fields["conversion_ms"])
    if wrapped and not run:
        raise ValueError("Incomplete launcher log: no valid Play start.")
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--min-draws", type=int, default=2500,
                        help="Exploration only: omit windows below this draw count. Use 0 for matched route excerpts.")
    args = parser.parse_args()
    with args.log.open(encoding="utf-8-sig", errors="replace") as stream:
        try:
            rows = parse(stream, args.min_draws)
        except ValueError as exc:
            parser.error(str(exc))
        summaries = list(report(rows))
    if not summaries:
        parser.error("No matching Play windows. Check the log or lower --min-draws.")
    columns = dict.fromkeys(key for row in summaries for key in row)
    writer = csv.DictWriter(sys.stdout, fieldnames=list(columns), lineterminator="\n")
    writer.writeheader()
    writer.writerows(summaries)
