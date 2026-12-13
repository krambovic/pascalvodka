"""Summarize launcher logs locally. No game files or network required."""

import argparse
import csv
import math
import re
import statistics
import sys
from pathlib import Path


def percentile(sorted_values, fraction):
    if sorted_values:
        return sorted_values[round((len(sorted_values) - 1) * fraction)]


def report(rows):
    for (run, render, output, generator), windows in rows.items():
        fps = sorted(w["fps"] for w in windows)
        samples = sorted(t for w in windows for t in w.get("intervals", []))
        result = dict(run=run, render=render, output=output, generation=generator,
                      windows=len(windows), median_window_fps=statistics.median(fps),
                      min_window_fps=fps[0], max_window_fps=fps[-1])
        if samples and sum(samples):
            seconds = sum(samples) / 1e6
            result.update(seconds=round(seconds, 2), frames=len(samples),
                          base_fps=round(len(samples) / seconds, 2),
                          shown_fps=round(sum(w.get("shown", 0) for w in windows) / seconds, 2),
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
        yield result


def parse(lines, min_draws):
    rows = {}
    run = 0
    active = False
    for line in lines:
        if line.startswith("[launcher] Play "):
            active = not line.startswith("[launcher] Play finished")
            if active:
                run += 1
                render = output = generator = "unknown"
                pending = {}
                current = None
            continue
        if not active:
            continue
        if match := re.search(r"max_render=(\d+x\d+) max_upscale=(\d+x\d+)", line):
            render, output = match.groups()
        if match := re.search(r"(\w+) frame generation: on, .*?\((\d+x)\)", line):
            generator = " ".join(match.groups())
        elif "frame generation off at the start" in line or "frame generation: off" in line:
            generator = "off"
        if "frame sample " in line:
            pending = {key: float(value) for key, value in
                       re.findall(r"(\w+)=(?:Some\()?([\d.]+)", line)}
            if match := re.search(r"intervals_us=\[([\d, ]+)\]", line):
                pending["intervals"] = list(map(int, match[1].split(",")))
        if match := re.search(r"host: ([\d.]+) fps, .*?, (\d+) draws/frame", line):
            current = None
            if int(match[2]) >= min_draws:
                current = dict(pending, fps=float(match[1]))
                rows.setdefault((run, render, output, generator), []).append(current)
            pending = {}
        if current is not None and "LARP_CARD_TIMES" in line:
            match = re.search(r"mesh-shader draws ([\d.]+), other draws ([\d.]+), dispatches ([\d.]+)", line)
            if match:
                current.update(zip(("mesh_ms", "draw_ms", "dispatch_ms"), map(float, match.groups())))
    return rows


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--min-draws", type=int, default=2500,
                        help="Filter low-draw windows such as menus. Use 0 for all.")
    args = parser.parse_args()
    with args.log.open(encoding="utf-8-sig", errors="replace") as stream:
        summaries = list(report(parse(stream, args.min_draws)))
    if not summaries:
        parser.error("No matching Play windows. Check the log or lower --min-draws.")
    columns = dict.fromkeys(key for row in summaries for key in row)
    writer = csv.DictWriter(sys.stdout, fieldnames=list(columns), lineterminator="\n")
    writer.writeheader()
    writer.writerows(summaries)
