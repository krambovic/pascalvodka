# GTX 1070 handoff · 2026-12-13

## Resume here

Continue from `fix/1070-input-pool-test` on the maintainer's fork. This branch includes
the compact job table (`c15eab9`), buffer barrier (`7930546`) and optional profiling (`7a9d33d`). The local package
still uses [`7a8a3ba`](https://github.com/krambovic/pascalvodka/tree/7a8a3baa574ebd9c496d8cf636e18a6c28cc6b47)
on `fix/1070-candidate-notes`. Check the checkout before editing. The isolated packaging
clone points to a local checkout, so verify the fork URL before pushing.

The build is an experimental 0.8.2 candidate. Preview 1 (`9711703`) remains the rollback.
No in-game run was requested or performed. Do not start the title. No overall FPS, visual quality
or long-session stability gain has been established.

## Local candidate and rollback

Use the launcher in `Desktop/vodka-1070-7a8a3ba`. Its portable config selects the matching
executable and a separate copy of the fork's data and saves in `D:\Pascal1070-Data-7a8a3ba`.
The original fork folder `Desktop/vodka-1070` remains intact. Both use the fork's existing
shader and MeshEmu caches on D:. Balanced is still 1080p with FSR, sharpening 0.4,
a 30 FPS cap and frame generation off. The ZIP is a clean package without private settings,
saves or the locally installed FSR and SDL runtimes.

The isolated source and ZIP are under `D:\Pascal1070-build\source-7a8a3ba` and its `dist` folder.
The original workspace's `dist` contains Preview 1. The release executables carry build ID `7a8a3baa574e-20261213153714`. After the checkout changed, the first packaging
attempt stopped because `frame-report.py` was missing. The clean candidate clone passed release
checking and packaged those binaries with `-SkipBuild`. The two compiled variants of shadow
shader `191ecaed66eea3b1` differed under the local compiler. Their sources were unchanged.
Both variants were taken from the SHA-256 verified Preview 1 archive. Every packaged replacement
matched Preview 1 byte for byte. The extracted files, shader selection test and local install check passed.

| Artifact | SHA-256 |
|---|---|
| vodka.exe | `c187c7855ed8f3d925ede3609b0bdac43be9854282f5e2bc52d9c832ada2ad93` |
| vodka-launcher.exe | `72cd9c7429ec98d7894e7bd048eb414d7314567067eb830d40a7e526b40404e7` |
| Candidate ZIP | `d44f02fbb680d9f08ffda5bbbb21dd0389ec4d8d719b724e7f109ccc682d6393` |
| Preview 1 ZIP | `2662bb3717bcd208f31563b57ffc6cf224c771ae08b3b33bf1c1da78bb748a17` |

## Changes since Preview 1

| Commits | Scope |
|---|---|
| `d763fdd`, `aa70c10` | Fixed recent MeshEmu source slots and borrowed the corner draw signature and scratch resource. |
| `f865732`, `7d5370c` | Cached stage access flags and startup shader exclusions. Live exclusions remain dynamic. |
| `bbef3bd`, `866f1d9` | Checked recording IDs before writing to the batch and reused GPU addresses from buffer shadows. |
| `c667d01`, `868d543` | Retained both generations of motion and depth inputs through the GPU fence. Combined the first clear with preparation and reused descriptor and pyramid bindings. |
| `ae78cbe`, `7a8a3ba` | Added an independent texture readback check and recorded coverage in ISSUES.md and CHANGELOG.md. |

## Unpackaged MeshEmu changes

The shader derives the output slot from its thread index. Each job now uploads three words
instead of four. A 256-job table needs 3,088 bytes including the header, down from 4,112.
The draw record stays at 16 bytes. No settings changed.

The extended `corner_batch_uses_fresh_records_after_list_reset` test passed on the GTX 1070
with the old and new layouts. It checked the full table, duplicate reuse at capacity, overflow,
an invalid input and a second recording with two jobs. The fixture uses one input buffer.
The separate four-source test below exercises immediate indirect consumption.
The 28 focused tests, workspace suite and release check passed. See ISSUES.md for both test binary hashes.

The mesh conversion now orders UAV writes to the scratch buffer before indirect fetches
using the same buffer barrier as the other argument conversions. It preserves the previous
rectangle cache invalidation. The new `corner_indirect_consumes_four_sources` test uses
four simultaneous inputs, scratch growth, invalid records, 15 recordings and GPU statistics.
Run this ignored test alone with `--nocapture`. Both versions passed. The measured difference
was within the spread of repeated runs. See ISSUES.md for timings and scope.

GPU timing log now separates conversion zones and measures unique job counts at batch
retirement. Use `python -B scripts/tests/test_frame_report.py` for the CSV tests.
The historic log recorded 77.9 draws per pass at 16,384 passes. It cannot establish
the number of unique jobs. In the last 500 hitch entries the median GPU wait was
44.35 ms and PSO wait was reported as 0.0 ms throughout. This was an older run with
FSR 2x generation and a 960x544 render size. It is not a baseline for Balanced.

## Input pool stress test

The test-only branch on `4f0e92b` adds `input_pool_survives_delayed_completion_and_format_change`.
Run it in a fresh process. With the graphics queue held behind a fence, all twelve pairs
remained busy through input reset. After completion, eleven pairs could switch vector format.
The twelfth remained pinned until history was released, then became reusable without allocation.
Two runs passed. The separate MVFG reset readback passed in both preparation modes.
Presentation pacing, real motion and repeated display changes remain open.

## Diagnostic build

A supplemental check exposed an unresolved `larp_core` import in `askwhy.rs` (E0433).
The GPU crate now enables the existing workspace dependency only with `diagnostics`.
Both `cargo check --release --locked -p larp --features diagnostics` and
`cargo test --locked -p larp-gpu --features diagnostics` passed (598 passed, 23 ignored).
The launcher GPU timing option works in a normal build.

## Offline evidence

The machine has an i5-9400F with AVX2, 16 GiB RAM, a GTX 1070 8 GiB on adapter 0,
driver 582.78 and Windows 11 Pro build 26300. Builds and tests used an SSD.
The workspace suite and all 44 launcher tests passed. The workspace summary includes a nested
subprocess test. Hardware checks below ran separately from the normal suite.

- MeshEmu returned 7 then 23 groups after resetting the same command list. Duplicate records
  reused their slot and the invalid record produced a zero draw.
- MVFG readback matched all three outputs for four 64×17 frames with a history reset in both
  preparation modes. Eight compressed texture layouts matched CPU detiling byte for byte.
- The strict debug-layer test stopped at `D3D12GetDebugInterface` with `0x887A002D`.
  The readback-only test does not check the D3D12 diagnostic queue.
- GPU timestamps below cover preparation plus the first clear only. Each cell is the median
  of five runs of 50 timed samples per build. Motion output matched byte for byte at all four
  sizes. These synthetic inputs do not cover actual camera movement or a full frame.

| Render size | Standard Preview 1 → candidate (ms) | Tiled Preview 1 → candidate (ms) |
|---|---:|---:|
| 960×544 | 0.160768 → 0.150528 | 0.151552 → 0.136192 |
| 1112×624 | 0.211968 → 0.198656 | 0.202752 → 0.180224 |
| 1280×720 | 0.277504 → 0.260096 | 0.271344 → 0.240640 |
| 1111×621 | 0.210944 → 0.197632 | 0.202752 → 0.180736 |

## Reproduce the checks

Set `DXC` to an installed x64 Windows SDK compiler and choose a writable build directory on an SSD.
On the 16 GiB host use two build jobs, one for the full test suite. Keep the launcher target separate.

```powershell
$env:CARGO_BUILD_JOBS = '2'
$env:CARGO_PROFILE_TEST_DEBUG = '0'
$env:CARGO_TARGET_DIR = 'D:\Pascal1070-build\tests'
cargo test --locked --workspace --no-fail-fast -j 1
$env:CARGO_TARGET_DIR = 'D:\Pascal1070-build\launcher'
cargo test --locked --manifest-path launcher/src-tauri/Cargo.toml -j 1
$env:CARGO_TARGET_DIR = 'D:\Pascal1070-build'
cargo check --release --locked -p larp
./scripts/build-release.ps1 -LowMemory -SkipInstaller
```

For GPU readbacks set `LARP_DEFER_LISTS=0` and use a separate test cache. Run the ignored tests
listed in ISSUES.md individually. Run the MVFG test in fresh processes with `LARP_MVFG_FAST=0`
and `1`. The test binary used the local Agility SDK 620 exports and matching D3D12 folder.
Check the packaged shader selector with `LARP_SHADER_REPLACE` pointing to the extracted
`shader-replace` directory and the ignored test `packaged_shadow_variant_for_blackwell_616_92`.

## Next work

Prioritize the base render path with frame generation off. Profile indirect conversion batch
occupancy and pipeline waits before changing image quality. Verify live shader exclusions
while recording. Test the MVFG output with moving edges and camera cuts.
Keep the existing Balanced profile until there is comparable evidence. The next in-game
validation requires the maintainer to change the current no-launch instruction. Use the same
route, settings, driver and cache state on both builds. See README.md for the comparison protocol.

AI assistance: Codex · GPT-6 · implementation, offline testing, packaging and handoff
