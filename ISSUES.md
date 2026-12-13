# Compatibility queue

GitHub issues are the live queue; this file is the map. It says which track a report belongs to, what a port
is waiting for, and what a tester can do next. Read [AGENTS.md](AGENTS.md) for the evidence a report needs.

## GTX 1070 local render candidate

Uncommitted on 2b57296. The [latest handoff](HANDOFF.md) records synthetic
evidence for separate queue readback, compatible fallback lists, six extra
compute miss forms and experimental mesh batching. Pending checks include
mixed-queue landing under pressure, actual pipeline selection and image
parity. No title run or release validation.

## GTX 1070 queue and buffer heap checks

**Candidate** `403db70` against `04fd4c2` on Core i5-9400F, GTX 1070
8 GiB, driver 582.78, Windows 11 Pro build 26300. In the linked test
binary, `host::wait_test_support::delayed_queues_wait_for_their_own_event_or_poll_target`
held the graphics and compute queues behind independent gates. Both
threads waited for six successive fence values each using reusable
events or the no-event polling fallback. This and the 21-texture paging
test passed with `LARP_CARD_WAIT` set to off, report and watchdog.
The removal and timeout outcomes use a simulated clock and fence.
See [HANDOFF.md](HANDOFF.md) for the linked binary hash and build setup.

The optimized local CPU harness used the range merge, rebuild and
publication functions from the two revisions with synthetic submissions,
eight owners, aliases and readbacks. It measured adding and retiring an
update against a fixed backlog. The mixed case changes four ranges every
fourth iteration. The all-writer case changes four each iteration. A
separate test searched fragmented buffer heaps at eight request sizes
from 64 KiB to 32 MiB. The old and new results matched. Times below are
microseconds per operation, medians of three runs of 25 alternating paired
samples after two warmups, rustc 1.98.1 with -O.

| Entries | Mixed index update, before / after | All writers, before / after | Heap search, before / after |
|---:|---:|---:|---:|
| 1 | 0.165 / 0.056 | 0.208 / 0.205 | 0.020 / 0.011 |
| 8 | 1.276 / 0.324 | 1.514 / 1.290 | 0.127 / 0.048 |
| 64 | 13.442 / 3.149 | 17.390 / 12.825 | 0.956 / 0.309 |
| 256 | 76.016 / 16.781 | 97.112 / 66.512 | 3.786 / 1.181 |

A first prototype shifted existing ranges before deciding to sort large
batches. That regressed the 36-range case and was discarded. Final bulk
updates keep the full sort. At 8 entries with 36 ranges every iteration,
the medians were 2.653 and 2.654 us. The benchmark excludes actual lock
contention, driver costs, rendering and frame rate. No reduction in VRAM
usage is claimed. AI assistance: Codex · GPT-6 · code and offline checks.

## GTX 1070 texture readback

**Candidate** `0cd43e2` against `48a7f22`, with completion checks through
`1731032`. On the Core i5-9400F, GTX 1070 8 GiB, driver 582.78, Windows
11 Pro build 26300, the D3D12 test
`host::wait_test_support::mip_readback_matches_upload_across_reused_lists`
matched every byte for three reads each of 63×7×3, 64×5×2, 1×1×1 and
257×17×2 RGBA8 textures. It exercises padded and tight rows, array offsets
and reuse of the private command list. It also passed in all three wait modes.
See [HANDOFF.md](HANDOFF.md) for the linked test hash and build procedure.

The local CPU harness compiled the two row packers with rustc 1.98.1
and `-O`, using synthetic, initialized system RAM, 256-byte pitch alignment
and one RGBA8 surface. The baseline includes the mapped-buffer copy and
conversion to Arc. Both outputs matched. Times per image are the median
of three run medians, each with two warmups and 25 alternating paired
samples. No driver, GPU wait, disk I/O or frame rendering was timed.

| Dimensions | Previous CPU time | Direct packing |
|---|---:|---:|
| 63×7 | 221 ns | 102 ns |
| 257×17 | 2,126 ns | 655 ns |
| 1024×1024 | 2.806 ms | 0.879 ms |
| 1920×1080 | 5.641 ms | 1.835 ms |
| 2047×1024 | 5.586 ms | 2.081 ms |

Real mapped-memory throughput, frequency of this path and frame-rate
impact remain unmeasured. AI assistance: Codex · GPT-6 · code and tests.

## Combined lighting comparison with the previous portable build

**Candidate** `ef854f1` against `da3724b`. The two isolated source checkouts supplied
the embedded shaders. The D3D12 fixture ran capture, mean, placement, gather, one
half-resolution reflection and diffuse resolve in sequence. It used the same protocol
as the gather test below with synthetic inputs, five scenes and three depth sizes.
The table reports the mostly-geometry case with zero sky weight. All 15 readbacks
matched for diffuse texels, reflected texels, point coefficients and cell history.

| Depth size | Previous (us) | Candidate (us) |
|---|---:|---:|
| 960x544 | 729.312 | 708.256 |
| 1112x624 | 846.176 | 823.424 |
| 1280x720 | 1051.460 | 1021.410 |

Process medians at 1112x624 ranged from 845.952 to 894.592 microseconds before
and 822.752 to 867.712 after. The ranges overlap. The synthetic sequence includes a
single reflection and a single gather. In a real frame the passes may be interleaved,
repeated or skipped. The older four-pass comparison below has a different baseline
and scope. No in-title run or frame rate is reported.
Harness SHA-256 `d8709d3984690647a80a91ae6e87f65db8ac15781148b53bb090de3c2f65b5c9`.

## Ambient descriptor scan

**Candidate** against `fe646d4`. Resolve and reflection fallbacks now walk the shader
resource declarations once in order. The fixed slots still require a matching declaration.
Descriptors, stencil views and dimensions are checked live on every dispatch. For N
distinct matching declarations and a full scan, the former nested lookup could inspect
N(N+1)/2 extra declarations. Historical fallback diagnostics showed 45 table entries
including multiple kinds. They do not measure CPU time.

A standalone model produced the same first matching slot in 50,000 synthetic comparisons
covering mixed roots, kinds, duplicates, stencil rejection, missing views and no matches.
The focused unit test also checks changed availability on a second lookup. Actual descriptor
heap contents and frame cost remain unverified. Local comparison SHA-256
`ed9c147f64f3eb26b21bbfba3f95cb589ed7b9754ef3eed2753f564d809f43c3`.
GPU regression test SHA-256 `852b01664c309c9b446b5d4abfd95592de1934827d79fb8c3f5d6ad65bbb63fe`.

## Main render thread counters

**Candidate** against `eee015e`. MeshEmu corner draws and omitted far shadow draws
use the existing 16 padded counter shards. Each worker uses the same shard as for
normal draws. Lifetime totals are summed for logging. Shadow counters drain once per
report interval. A racing increment can appear in the next interval. No shadow
selection, drawing or synchronization rules changed.

A local optimized Rust microbenchmark on the i5-9400F replayed 500,000 counter updates
per worker, three corner draws per omitted shadow, alternating build order. Each pair
checked the exact totals. Median wall nanoseconds per update across workers over 13
iterations after two warmups, including the two worker barriers and excluding thread
creation. No GPU commands, frame simulation or title launch.

| Workers | Original | Sharded |
|---:|---:|---:|
| 1 | 7.97 | 8.08 |
| 2 | 18.67 | 4.06 |
| 4 | 19.48 | 2.07 |
| 6 | 19.61 | 1.57 |

Single-worker results overlapped. These synthetic contention levels may exceed actual
recording. The concurrent drain test also covers six writers sharing two shards.
Both D3D12 MeshEmu tests passed with timing enabled. CPU harness SHA-256
`6ff6846f2892534dd54ad0096299ef5a937804ecb1a0c2205e40ab12971866d5`.
GPU test SHA-256 `83e0b14b7dbbfe2ad4617909d653e7ae0f3b191857a1c37cb36df586a2e3eb43`.

## GTX 1070 screen radiance capture

**Candidate** against `3147d40`. Five lanes per cell read the 5 by 5 grid in columns.
All 160 lanes populate a 9,600-byte shared array. The first 32 sum the samples in
row-major order. Cell counts, temporal weights and dispatch dimensions stay the same.

| R11G11B10 input | Original keep (us) | Parallel keep (us) |
|---|---:|---:|
| 960x544 | 24.576 | 14.240 |
| 1112x624 | 26.624 | 15.360 |
| 1280x720 | 29.440 | 16.384 |
| 1111x621 | 27.584 | 15.360 |
| 800x450 | 22.528 | 13.120 |
| 1920x1080 | 32.768 | 18.336 |

Same protocol as gather, with a synthetic radiance input and zero share history in
the table. The timing harness checked seven input patterns per size, including existing
history and share filtering. All cell words matched. The ignored Rust fixture also
ran capture before mean, placement, gather, diffuse resolve and reflections on eleven
synthetic inputs. Release check and workspace suite passed. No title launch.
Timing executable SHA-256 `6e6454f8df985b9f595aafa3884f0cf8bd00a952455555644982526b11f4f592`.
Rust GPU test SHA-256 `53379a98e8e4b912eb63861c8d1ac8c627ac07e99e83ee66cee8ec9477cf0993`.

## GTX 1070 half-resolution reflections

**Candidate** against `f984982`. A group votes on surface coverage before staging
25 RGB coefficient sets. Sky texels stay untouched. Small images use the old kernel,
and outlying taps on smaller UAV mips read directly. The GTX 1070 test used R11G11B10_FLOAT
with synthetic light and depth, the same timing protocol as the gather below and seven
inputs per size. Packed texels matched exactly with sky weights 0, 0.35 and 1.
Here are the GPU microseconds per pass at sky weight 0, original to tuned.

| Reflection size | Mostly geometry | Half sky | All sky |
|---|---:|---:|---:|
| 480x272 | 56.320 to 45.056 | 38.656 to 32.736 | 15.360 to 15.360 |
| 556x312 | 67.552 to 54.912 | 44.032 to 38.912 | 18.432 to 18.272 |
| 640x360 | 87.040 to 67.296 | 56.320 to 48.032 | 22.528 to 22.240 |
| 556x310 | 67.520 to 54.272 | 45.056 to 38.912 | 18.432 to 18.304 |
| 400x225 | 48.128 to 34.816 | 31.456 to 25.344 | 10.112 to 10.176 |
| 960x540 | 154.496 to 133.888 | 101.376 to 91.136 | 41.984 to 41.984 |

A version that loaded all tiles before checking sky regressed from 18.432 to 31.552
microseconds at 556x312 on all sky and was discarded. Only 10 of 74 historical log
intervals recorded any reflection dispatches. Frequency on this build remains unknown.
The title was not launched. Release check, workspace suite and the separate eleven-input
ambient readback passed, including a smaller UAV, odd edges and the small-image fallback.
Local timing executable SHA-256 `98e91ca0ad128dab4b573363e44162b0336e2377be0a505ad74f73bfd65e8fe4`.
Rust GPU test SHA-256 `70557c85e43c56cfb4450415faa1b7a098b81dbc4fd5cf3d8ca104ed6ffbe15d`.

## GTX 1070 ambient resolve and combined lighting

**Candidate** on `fix/1070-ambient-resolve`, based on `89cd404`. The [local build and
checksums](HANDOFF.md#local-candidate-and-rollback) correspond to `da3724b`. Each 8 by 8 group
stages up to 16 RGB coefficient sets in 768 bytes of shared memory. The shader keeps
the same depth taps, dither, 12 occlusion samples, weights and packing. Small targets
(below 768 wide or 432 high) and constant lighting use the standard resolve.

GPU microseconds measured with the gather protocol below against `9f14cff`.
The sequence times mean, placement, gather and resolve back to back with UAV barriers.
These passes can occur at different points in an actual frame. The sequence excludes
the radiance capture, other render work and presentation. It is a synthetic workload.

| Depth size | Original resolve | Tiled resolve | Original sequence | Tuned sequence |
|---|---:|---:|---:|---:|
| 960x544 | 384.000 | 312.064 | 851.296 | 649.248 |
| 1112x624 | 506.880 | 414.400 | 973.184 | 801.120 |
| 1280x720 | 680.960 | 555.008 | 1200.800 | 892.384 |
| 1111x621 | 505.856 | 412.672 | 978.112 | 751.328 |
| 768x432 (sky) | 109.568 | 68.608 | 577.760 | 407.072 |
| 848x480 | 305.152 | 241.664 | 772.448 | 581.024 |

At 1112x624 the five sequence medians ranged from 946.24 to 1034.62 microseconds
before tuning and 751.936 to 803.328 after tuning. All packed light and cell history
words matched, including a separate sweep of 48 synthetic inputs through 1920x1080.
The Rust test now checks the full texture, point buffer and cell history on eight
inputs, including 736x416 fallback, 768x432 and 769x433. Run the ignored test separately
as described in HANDOFF.md. No in-title run or FPS measurement.

| Local check | SHA-256 of executable |
|---|---|
| Resolve timings | `8ca7d2c07078e9b534d8c69ea9a08046370ff5ae2cddcc8a0ae2e2c78f4126f6` |
| Sequence timings | `d9e3fbf3a2387890ee8f76e388f8290eee289facdf6a5e552f1c031cc76f1eb3` |
| Size sweep | `343ee6b72c06867c659c263690a96acc704df75ed3283f3e84366c25b1ba1982` |
| Rust readback | `9d049cbf138fc74a1d7b8f7c6f2a41ca95261db83ae15088cbba242a6392aaaa` |

## GTX 1070 temporal light mean

**Candidate** on `fix/1070-ambient-mean`, based on `e444f96`. With the same six fixtures
and timing protocol as the gather below, the serial mean measured 41.984 microseconds
per dispatch and the shared input version measured 14.336 microseconds. The four output
words matched exactly with fresh and existing history. The full ambient readback also
matched after executing the mean, placement and gather in order. The test binary had SHA-256
`6a918f468255589942bad0a08eaa11e9c9a37ff9dd7eed011ac995e33fc11d8a`.
No change to the averaging weights, light level or number of samples.

## GTX 1070 ambient lighting

**Candidate** on `fix/1070-ambient-gather` against `9f14cff`. This is the runtime HLSL for
indirect lighting. The 160 by 90 point grid, light weights and all 2,304 inputs per point
are unchanged. Both layouts produced identical bits for all 172,800 float components per
scene. Unrolling the accumulation loop changed results, so only the tile loads are unrolled.

The timings below are GPU microseconds per gather including its UAV barrier, measured
on the GTX 1070 host below with synthetic depth and light buffers. Each result is the
median of five process medians, 51 samples after five warmups per layout and scene.
The D3D12 harness alternated order using D3DCompile cs_5_1 and graphics queue timestamps.
Preparation, readback, presentation and frame generation are outside the measured interval.

| Depth size | Original | 32 by 6 threads |
|---|---:|---:|
| 960x544 | 396.288 | 320.512 |
| 1112x624 | 395.264 | 321.536 |
| 1280x720 | 398.336 | 322.560 |
| 1111x621 | 395.264 | 321.536 |
| 736x416 (sky) | 395.264 | 319.488 |
| 848x480 | 394.240 | 320.512 |

Timing harness SHA-256 `6566fc948313cbddf405cab190d9aa02bbea3ce71c858eccdc6b222673899580`.
The separate ignored Rust test `ambient_points_match_the_standard_shader` also passed on
all six inputs, test executable SHA-256 `c3676ad94b7899f058debeed713e9513cf78adbd36209fa38f14f6ad2e4b866d`.
The title was never launched. Scene coverage, full-frame performance and driver variance remain open.

## GTX 1070 input pool under queue delay

**Candidate** on `fix/1070-input-pool-test`, based on `4f0e92b`. This addition is test-only.
The ignored `input_pool_survives_delayed_completion_and_format_change` test passed twice on
the host below. The graphics queue gate delayed 24 texture copies while the test requested
another input pair and a format change. Both requests returned no slot at capacity.
After completion and list release, eleven idle pairs accepted R32G32_FLOAT vectors.
The pair held for history retained R16G16_FLOAT and was reused once released.
The ordinary MVFG history test also passed with fast preparation off and on.
Test executable SHA-256 `9421d26aca6904f36c03e7c75c784bbb3a6bf8ecc7b9ded9714299e33709d706`.
A live swap chain and presentation pacing remain outside this fixture.

## GTX 1070 mesh profiling

**Candidate** on `fix/1070-mesh-profile`, based on `7930546`. The four-source fixture passed
on the same host with `LARP_CARD_TIMES=0` and `1`. Every measured recording reported
2,560 unique jobs in 32 batches (31.25% fill) when enabled and no samples when disabled.
The profiled run measured 163.84 microseconds across 32 conversion zones and 313.44
microseconds including point draws, medians after four warmups. This workload excludes
the proxy and scene shaders. GPU test executable SHA-256
`86df878f013c46e2cf22ef67038eb308568a276c79dcc0beb0ef1d1c01e603a2`.

Four CSV tests passed. Historical output was byte-identical across four groups.
A live profiled title log is still needed for end-to-end validation.

## GTX 1070 MeshEmu buffer barrier

**Candidate** on `fix/1070-mesh-barrier`, based on `c15eab9`. The synthetic four-source
`corner_indirect_consumes_four_sources` test verified input vertices and compute invocations
across 15 recordings on the host below. Each recording used 32 conversions and 2,560 point
draws with no pixel shader. GPU timestamps include both conversion and drawing.
The first four recordings warmed up each process. Eight runs per variant in ABBA order
gave the following medians of process medians. The ranges overlap.

| Barrier | Median (range), microseconds | Test executable SHA-256 |
|---|---|---|
| Global | 310.31 (309.02 to 313.98) | `61377b11110a51a5e09f68345ead8262437d6fb7d49e4109185a3e2504fe2fc8` |
| Scratch buffer | 309.79 (308.51 to 310.82) | `d63089f34437c979e97e08b3e6a27c9c9071349afbb093aa80c04ff908851a21` |

This checks the direct D3D12 consumer. Concurrent unrelated GPU work, the mesh proxy
and in-game timing remain untested. The title was never started.

## GTX 1070 MeshEmu upload table

**Candidate** on `fix/1070-mesh-batches`, based on `89ce721`. The expanded D3D12 test
`corner_batch_uses_fresh_records_after_list_reset` passed on both layouts using the host and
settings below. The first recording filled 256 slots, reused a duplicate and rejected a new
job at capacity. The second returned 23 groups after reset. All 258 readback records matched
their expected values. Test executables used the same fixture and Agility SDK 620 exports.

| Layout | GPU test executable SHA-256 |
|---|---|
| Original with expanded test | `81a8ebe584ab9304d5ceae34a63aea1be1dbbb4a2cc5631732541a30248e3c5b` |
| Compact | `4487be1cd7c60a600c6e56740da562f30bdff0e1d9120ef35ad505a4fe2b5f67` |

The local build at `4f0e92b` includes the compact layout. See the four-source and timing checks above.

## GTX 1070 candidate after Preview 1

**Candidate** at `ae78cbe`, based on Preview 1 (`9711703`). The source comparison covers VODKA
`ad61e457`, PascalVODKA `38f857f` and this fork. All tests below use synthetic data.
The title was never started. No in-game FPS, visual parity, cache or stability claim follows from these checks.

The test host has a Core i5-9400F with AVX2, 16 GiB RAM, a GTX 1070 8 GiB (adapter 0, driver 582.78)
and Windows 11 Pro build 26300. The D3D12 tests used an SSD and `LARP_DEFER_LISTS=0`.
The GPU test executable had SHA-256 `066a660869a9d8930bfd2a30b80e51eba44920effbc8b35dfb25076ca1ce4a69`.

| Area | Offline evidence | Remaining coverage |
|---|---|---|
| MeshEmu | A reused list returned 7 then 23 groups, with duplicate slots shared and invalid records zeroed. | Indirect draws under the proxy, cache warmup and a sustained drive. |
| Pipelines | Draw and pipeline tests passed, including the culling exception to startup exclusions. | Live changes, shader fallback and compilation stalls in a fixed scene. |
| MVFG | Four 64×17 solid inputs produced three correct outputs per step, including reset, with `LARP_MVFG_FAST=0` and `1`. | Moving silhouettes, camera cuts and HUD edges. The synthetic pool test is recorded above. |
| Texture layout | Eight compressed texture cases matched the CPU byte for byte. | The separate debug-layer test stopped at `D3D12GetDebugInterface` with `0x887A002D`. |

Use the ignored tests `corner_batch_uses_fresh_records_after_list_reset`,
`pooled_history_survives_until_completion_and_resets` and `detile_readback_without_debug_layer`
in separate processes. Run the MVFG test once per setting. The reference executable for rollback is
Preview 1, SHA-256 `3d838059b0691d21b6a4a679974dfaffacd9d33da98e3b83ee1d9551adc21800`.

AI assistance: Codex · GPT-6 · implementation, source comparison and offline D3D12 checks

## Tracks

| Track | Issue | Starting point | What counts as verified |
|---|---|---|---|
| **HDD / slow storage** | [#8](https://github.com/CheatoOfficial/pascalvodka/issues/8) | larp #6267 (`3771517c`) asks a file's length once instead of before every DirectStorage read; larp #3784 (`9791c96c`) decodes BCPack in a faster crate. Both are on the `port/078` line. | Same route and settings on a real 7200 rpm HDD: cold load time, asset pop-in, and the count and length of stalls, against the previous build. Then the same with the shader/pipeline cache on an SSD, if you have a small one. |
| **Older CPUs (no AVX2)** | [#9](https://github.com/CheatoOfficial/pascalvodka/issues/9) | A second release build below `x86-64-v3`, plus the static translator from [Elzu400/larp-pascal-ivybridge](https://github.com/Elzu400/larp-pascal-ivybridge) (from allydevs0/unlarp-ivybridge), plus a `d3d12.dll` built without AVX2. | Startup, device creation and world entry on a real non-AVX2 CPU. Emulation is not evidence. |
| **AMD Polaris** | [#6](https://github.com/CheatoOfficial/pascalvodka/issues/6) | 0.8.0 carries upstream's experimental Radeon support (adapter policy, texture remapping, car glass on RX 6000/7000, an `amdxc64.dll` guard). Reproduce on the RX 580 against that first, before any patch of our own. | Cold and warm boot, world entry, a fixed route and screenshots, with the GTX 1080 Ti kept as the regression baseline. |
| **Intel Arc / iGPU** | [#10](https://github.com/CheatoOfficial/pascalvodka/issues/10) | Nothing yet — needs a first log through device creation, shader preparation and world entry, with the adapter and driver. | A report per adapter and driver. An Arc pass does not establish iGPU support. |
| **Lighting / visual** | [#5](https://github.com/CheatoOfficial/pascalvodka/issues/5), [#7](https://github.com/CheatoOfficial/pascalvodka/issues/7) | Sun-shadow tiles, local-light miss forms and the ambient stand-in all landed in 0.7.x. #7 adds a repeatable motel checkpoint. | Same checkpoint, fixed exposure, at night and in direct sun, on the latest build. |
| **Mesh shaders** | [#4](https://github.com/CheatoOfficial/pascalvodka/issues/4) | The proxy no longer builds pipelines on the render thread (0.7.6). | The jail-door checkpoint, with no freeze on first entry. |
| **Startup crash** | [#2](https://github.com/CheatoOfficial/pascalvodka/issues/2) | The release bundles the Agility runtime in `D3D12\`; the log says which runtime it asked for. | A log from a machine that used to fail, through device creation. |

## Ports in the current batch

These are in 0.7.8: validated on the GTX 1080 Ti, then released. Later batches start again at Candidate.

| Port | Upstream | Stage | Note |
|---|---|---|---|
| Texture sharpness under an upscaler | Darp `acf12ab2` | In 0.7.8 | The console sampler's second LOD-bias field now reaches the host. Sampler tests pass. |
| `readfirstlane` upper half | larp #5912 | In 0.7.8 | One of upstream's two sites exists here. No unit test covers it; the in-game run is the check. |
| Zero-format 1D tiling probe | larp #6248 (`342140d2`) | In 0.7.8 | Safety fix; the title never hit it in recent logs. Upstream test included. |
| Sun shadow tile count and list words | larp #6164 (`eab552ed`) | In 0.7.8 | Counts with group-shared adds instead of wave operations, and reads/writes the tile list as `uint`. Fixed shadow lists that overlapped so the sun showed in a few tiles. |
| Texture D3D12 limits | larp #6288 (`97935c84`) | In 0.7.8 | Enforces dimension and mip limits instead of building an invalid layout. |
| DirectStorage file length | larp #6267 (`3771517c`) | In 0.7.8 | HDD track. Asked once at the first read. |
| DirectStorage failure diagnostics | larp #4955 (`49c242ad`) | In 0.7.8 | Names the file and its size in a decompression failure. |
| GPU memory released after locks | larp #6276 (`134918fa`) | In 0.7.8 | Drops the retired slab heap after the pool's lock. |
| Case-insensitive off words | larp #5852 (`d2713d0a`) | In 0.7.8 | `OFF` now reads as `off` in the readers that take a sentinel. |
| Installer converter check | — | In 0.7.8 | The check now requires the converter where the proxy looks, instead of accepting a copy it cannot find. |

### Triaged, not taken yet

| Commit | Why not |
|---|---|
| larp #5963 (`4b281624`) pager spin-loop throttle | 1,228-line rewrite of `pager.rs`; too large to port blind. |
| larp #2027 (`7553af89`) LoadLibraryEx hardening | Touches `kernel.rs` and the HLE host in ways this fork has changed; needs its own validation pass. |
| larp #3438 (`0d8cd4ec`) kept view second chance | Descriptor bookkeeping; candidate for the next batch with a texture test. |
| larp #5841 / #1586 (`cf0996a2`) worker panic recovery | Six files across the pipeline; candidate for the next batch. |
| larp #6271 water fringes, #3784 BCPack decode | Files this fork does not carry (`barriers.rs`, the fast-bcpack crate). |

## Waiting on hardware

| Item | Needs |
|---|---|
| Non-AVX2 build | A tester with a pre-Haswell Intel or pre-Zen AMD CPU |
| Polaris shader path | An RX 470/480/570/580/590 run with driver and VRAM |
| Intel adapter | Any Arc or iGPU log |
| HDD streaming | A cold run from a mechanical drive, with and without an SSD cache |

## After 0.8.0

- **Shader preparation is slower once.** The rebase changes the translator, so the first launch re-translates every pipeline: about 15 minutes at upstream's default worker count here, about 6 with `LARP_PIPELINE_WORKERS=24` (the tuned launcher now sets it). Later launches reuse the cache.
- **Radeon is upstream's now.** #6 starts from VODKA v0.7.0's experimental support rather than a patch we invent.
