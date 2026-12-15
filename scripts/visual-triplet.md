# Compare three frames offline

Use Python 3 and two existing capture sets. This does not start the title,
capture frames, or change settings.

```sh
python -IB scripts/visual-triplet.py template > A.json
python -IB scripts/visual-triplet.py compare path/to/A.json path/to/B.json
python -IB scripts/tests/test_visual_triplet.py
```

Generate a template for both sets and fill it in. Keep each manifest next to
its three frame files and use basenames, not absolute or parent-relative paths.

- Match build, render size, route, camera, time of day, cache warm-up, and
  profile (including exposure). Only vary the condition under test.
- Match the capture tap's ID, revision, effective size, mip and stage:
  **`final-scene`** or **`final-composited`** means binary P6 RGB8 PPM with
  sRGB code values (LF/CRLF after maxval); **`linear-post-bound`** means
  tightly packed little-endian R11G11B10_FLOAT with no header or row padding,
  from a verified tap after BOUND. A normal copy of the guest miss output or
  a final screenshot is not that linear tap. Never relabel one stage as another.
- Use three consecutive guest base frames with FG off: before, at and after
  one identified event. Match the clock source and supply measured `relative_us`
  from that event (negative, zero, positive). The absolute frame numbers need
  not match across the two runs. First compare independent A/A repeats. If
  justified by A/A, `--time-tol-us` allows a stated difference in neighbor
  timing; the default is exact. Do not invent timing for captures that lack it.
- Use the same three disjoint pixel rectangles: old highlight, its new
  location, and an unchanged control area.

The JSON report lists the worst local pixel and temporal-step differences.
With evidence from A/A, set `--pixel-tol` or `--step-tol`; both default to
zero. Units are linear light for raw, or sRGB code/255 for PPM. Global means
are information only; identical means do not pass a differing local comparison.

**Exit 0:** only the three selected regions passed. **1:** visual difference.
**2:** unsuitable or mismatched inputs. Metadata, route and timing are
operator declarations; the program checks consistency and hashes the supplied
files, but cannot prove they are the claimed captures. Do not infer frame rate,
whole-frame parity or shader causation from a passing clip. If you have not got
matched frames and timing, there is no comparison to report.
