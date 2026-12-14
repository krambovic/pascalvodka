# GTX 1070 handoff · 2026-12-14

## Latest checkpoint (2026-12-14, GTX 1070 city comparison)

- Tested code is 5e1c1da, including 3138067. The launcher exposes two, three or all sun cascades under Advanced with Pascal tuning on. Two remains the default and the selected comparison. This still omits distant mesh shadows. The previous 8fac525 log reported up to 12,156 skipped mesh shadow draws per frame in one interval. Local lights are separate.
- The previous run used 1120x624 to 1920x1080, XeSS Balanced and XeSS FG 2x. Median rates from reports with no missing inputs were 12.5 base / 25.0 displayed early (23 reports) and 8.5 / 16.9 later (22 reports). One late sample showed 6,998 MiB used against a 6,995 MiB DXGI budget. The 848 MiB of default buffer heaps held about 450 MiB live. The difference does not measure reclaimable VRAM. A 5.76 s frame remains unexplained.
- On this adapter new default heaps drop from 16 to 4 MiB when retained bytes exceed live bytes by at least 96 MiB. Current heaps keep their original bounds, with no reuse. LARP_SLAB_1070=0 restores the old policy. A synthetic placement model retained 0–188 MiB less depending on lifetimes. A standalone D3D12 check with 1,024 fresh 64 KiB buffers per run passed eight readbacks. Median CPU creation time rose from 8.09 to 11.41 ms per batch. Check for allocation stalls under streaming.
- New local comparison only, separate saves and caches. Adaptive lighting uses ambient 1.8, air 2, most 2, knee 0.45, night 0.075, calm 0.75, specular 0.3 and neutral 0. The diffuse reference and optimized paths matched at every pixel in 32 synthetic comparisons. The volume cap passed four synthetic 3D readbacks. Verify glare, missing shadows, reflection artifacts and temporal behavior on the same route. Inspect GPU timing log, enabled for this comparison, before attributing a cost to any pass. Disable profiling for final FPS comparisons.
- Offline release builds and installation checks passed. GPU library 755 passed / 68 ignored. Launcher Rust 56 passed / 3 ignored. TypeScript, Vite and targeted field checks passed. Full Node suite had the same seven failures on 8fac525 and candidate (missing modules, stale exports and handler fixtures). No title or GUI launched. No candidate FPS or per-pass GPU measurements. No public release.

AI assistance: Codex · GPT-6 · implementation, log analysis, offline tests and local setup.

## Previous checkpoint (2026-12-14, reduce temporary flight range collections)

- When releasing a flight without any closed groups, borrow the existing list of back ranges. Closed groups still take the original owned merge path, in the same order. No fence, queue, snapshot lifetime or diagnostic policy change. Based on the narrower borrowing idea from vanya890, LarpCity #778 (GPL-3.0-or-later; commit 4775a5770cec7ecbe9b40d388eacbb33d730a1d7).
- Shadow retirement skips the pending scan if no exact range was freed, and skips the temporary hash set for one free range. Two or more retain the original set path; the snapshot/card tests still run. Inspiration: talfour, MatiasAlfaroDev/larp-nvidia 7d96eac33d2390e20879d9e961f6e989e25ab0ab (GPL-3.0-or-later).
- Exact CPU envelope: 672 cases each with and without diagnostics for borrowing, and 199108 model filter comparisons for shadow retirement. Win11 offline plain larp-gpu library 754 passed, 68 ignored; exact shared-flight regression and release diagnostics check passed. No title, launcher or donor executable used. No gameplay, frame-time or whole-game FPS claims.

## Previous checkpoint (2026-12-14, avoid copying old DXIL for view-free validation)

- Miss forms and full forms without extra structure views can validate a borrowed host shader; no need to clone the old DXIL just before replacing it. The original cloned private candidate and binding checks remain when views need editing. Refusals still leave the original shader untouched; selection, replacement bytes and cache-key logic did not change.
- A separate Windows native CPU matrix reproduced all 26 equivalent outcomes, including refusals; old nonempty DXIL copies were 14 versus 6 across that fixture. That is a count of copies on the modeled code path, not loading time, driver activity, or game FPS. The temporary matrix is not part of this source commit.
- 753 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only, no title, app, driver, runtime downloads, existing installation or distribution touched.

## Previous checkpoint (2026-12-14, restored bindings readiness and smaller diagnostic PNG input)

- Saving or resetting Keybinds now rechecks readiness when it creates an initial bindings file or restores the missing configured file. Older async path results cannot overwrite the latest result. Ordinary key edits and shader preparation completion do not trigger extra scans. Windows inert Node: 27/41 old, 127/127 combined after; TypeScript noEmit passed. No runtime, process, preset or FSR behavior changed.
- Diagnostic target PNG dumping can borrow mapped RGBA8 and BGRA8/BGRX8 rows for the already-supported tested formats. The unchanged writer extracts the same RGB scanlines from the existing stride and drops alpha/X before unmap; other formats keep the existing converter. The full normalized RGBA intermediate would be 8,294,400 bytes at 1080p. A 720-case CPU model and two Windows Rust tests confirmed scanline equivalence including odd dimensions and varying alpha/X. No screenshots, title frames or FPS were recorded.
- 752 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only, no title, app, driver, runtime downloads, old installation or distribution touched.

## Previous checkpoint (2026-12-14, clarify safe side-by-side updates and rollback)

- README explains that a new MeshEmu version needs a separate parent folder and a freshly prepared launcher-config.json. The absolute paths in an old JSON can still direct a new launcher opened by itself to the previous copy. The selector detects this mismatch without rewriting that file. Returning to the previous version means choosing its original Root, not only changing Renderer.
- This is a source review and a documentation-only change. The configured core executable determines the updater's target; no rollback, updater, game or real installation was opened or changed. 750 library tests passed, 68 were ignored; offline release diagnostics checked. No distribution or configuration shipped.

## Previous checkpoint (2026-12-14, separate Play readiness from shader preparation)

- The launcher now distinguishes missing optional settings from invalid configured paths. The Play page gives the existing Browse/Clear actions when a configured bindings file or shader path is invalid. Picking a restored path again runs the existing check without writing settings.
- Prepare Shaders requires the game, core and cache paths and a valid shader override only if configured. Invalid bindings or data paths do not disable preparation; progress and Cancel stay available. The previously existing startup scan is reused. FSR, presets, backend validation and game configuration were not changed.
- Windows inert Node: 5/23 old, 109/109 combined after; TypeScript noEmit passed. Source audit covered 144 synthetic path combinations including the unchanged startup check count and no writes. This is a source/fixture result; no app or game was launched.
- 750 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only, no existing installation, driver, runtime downloads or distribution touched.

## Previous checkpoint (2026-12-14, reuse one upload read range and verify neighboring shader metadata)

- The texture object CPU upload path reuses its owned read-range vector only when there is exactly one job and one range. The full union remains for multiple ranges or jobs. Exact Windows CPU models kept the read plan and failure outcomes unchanged. A one-range case removed two allocator requests totaling 80 bytes; the 11-mip metadata fixture improved roughly 32.6–33.6% and the mixed fixture 17.5–18.4% over three paired batches. No I/O, pixel detiling, GPU time or game FPS was measured; shared and distinct-slice controls were comparable.
- A Rust-only test reads two valid synthetic pixel containers and confirms that a rejected text interface is local to its key, preserving the neighboring replacement and its valid metadata. No replacement selection logic, DXC, real shader assets or driver changes.
- README clarifies that the selector passes separate roots to the process it starts. PrepareOnly does not alter a later shell. Running the wrapper directly inherits any explicit overrides. No caches, settings or packages were changed.
- 750 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only, no title, app, real deployment or release archive touched.

## Previous checkpoint (2026-12-14, report runtime and shader verification accurately)

- The launcher now distinguishes a missing, unchecked or mismatched runtime from a verified file in the DLSS installation/repair notice and Play hints. A synthetic GTX 1060 example can install Streamline while correctly reporting that MFG-Unlocker still needs checking. Manual Install, Repair, Import, FSR settings and the GTX 1070 profile are unchanged. Windows inert Node: 75/86 before, 86/86 after; TypeScript noEmit passed.
- A shader diagnostic now says when an nvidia-od candidate was loaded without claiming it was selected. The warning also explains that an override bypasses only one check. Numeric driver ranges and fields, fallback logic, tests and shader bytes were unchanged. In-tree parsing and message consumers were checked separately.
- 748 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only, no title, app, driver, existing installation or distribution touched.

## Previous checkpoint (2026-12-14, verify both required Agility payloads in the release fixture)

- The offline ZIP test now distinguishes equal-length dummy D3D12Core and SDKLayers inputs and validates every byte of both expected entries plus EOF. It does not trust filenames, lengths or an internally refreshed ZIP checksum alone.
- Windows PowerShell 5.1 and 7 each reproduced the old test accepting a disposable fixture with swapped dummy contents. Both rejected that same fixture with the new test, reporting the incorrect D3D12Core bytes, and then passed the original mapping. No real DLL or public ZIP was packaged, changed or verified by this fixture.
- Packaging behavior, runtime dependencies and install defaults were not changed. 748 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only, no title or deployed installation touched.

## Previous checkpoint (2026-12-14, avoid automatic RTX presets on known Pascal GTX boards)

- A short verified PCI-ID list covers eleven variants of GTX 1050/Ti, GTX 1060, GTX 1070 Ti and GTX 1080/Ti. The launcher no longer recommends or applies the RTX preset for those IDs, including the continuation after a manually initiated runtime installation. Manual Install, Repair, Import and the MFG switch remain available. No game defaults or FSR configuration were changed. The exact existing GTX 1070 PCI profile (10DE:1B81) is unchanged.
- Windows inert Node replay: 21/58 before, 72/72 with the adjacent UI regression checks after; TypeScript noEmit passed without a real UI. The positive RTX, AMD, unknown and 1070 controls were preserved. This does not claim support for every old GPU or any measured game behavior.
- 748 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only, no title, app, installation, driver or binary release touched.

## Previous checkpoint (2026-12-14, targeted renderer coverage and bounded F9 graph scratch)

- The expanded F9 frame-time graph now selects the same upper median using bounded stack scratch rather than a temporary heap Vec. In 73,205 Windows CPU cases (35,700 wrapped rings), median bits, bars and styles matched exactly. For a full graph the isolated median operation made one 480-byte allocation before and none after. The recording path, minute history, refresh rate and whole-game FPS were not changed or measured.
- Added a test showing that a byte-identical warm NoMesh cache cannot replace a manifest-listed runtime shader. 95 inert cases passed under Windows PowerShell 5.1 and PowerShell 7. Runtime selection, manifest trust policy, packages and files were not changed.
- Extended the shader-form test for declared views without a fixed PSV structure. Eight native CPU cases passed, including expected rejections of three mutants. Production shaders, hardware features and variant selection logic were unchanged.
- 748 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only, no title, settings, existing installation or distribution touched.

## Previous checkpoint (2026-12-14, bound CPU texture upload cuts)

- CPU detiling respects the exact mapped upload range and ends after the last active element. In the 960x960 two-layer/two-mip integer-only example, the old range would be 128 bytes longer than the logical upload buffer. No old out-of-range slice was constructed, and no physical overwrite, crash or live driver failure was observed.
- All three callers provide the exact upload cut bound. If a placement cannot fit, that group is rejected before the first write. The row and depth stride, allocation size, copy plan, valid packing, and existing recoverable fallback are preserved. No new heap allocation.
- Five native Rust cases cover array mips, depth stride, block-compressed rows, short logical cuts and invalid placements. The synthetic Win32 CPU gate is not an FPS result. 747 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only, no title, existing installation or distribution touched.

## Previous checkpoint (2026-12-14, GPU detection, shader metadata and upload retirement)

- The launcher does not offer or apply an automatic GPU preset while DXGI detection is unavailable. The exact Pascal PCI match and existing manual, known NVIDIA and known AMD settings stay unchanged. Windows Node: 5/18 old, 32/32 with the other launcher fixes; TypeScript noEmit passed. No GUI was launched.
- Source-only and optional packaged validation now assert the dispatch-base user dword for the five Pascal shadow interfaces. An isolated Windows CPU fixture accepted the five original files and rejected all 20 parseable-but-wrong mutations. No production shader, package, compiler invocation or runtime selection changed.
- Removed early D3D12 GetDesc calls whose widths were discarded while deduplicating retired upload and scratch buffers. Order, first holds and the actual late budget accounting stay intact. Five Windows CPU-model tests passed, including 24 comparisons; a synthetic 128-unique case removed 128 early calls, not measured frame time.
- The separate pager mask experiment stays unmerged: Windows synthetic short ranges improved, but the 65-128 fallback slowed down. 742 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only update, no title, settings, existing installation or binary release touched.

## Previous checkpoint (2026-12-14, exact capture bounds and launcher status)

- Capture now limits mapped rows to the final active byte rather than assuming trailing row padding fits inside the readback buffer. The buffer allocation and copy protocol stay the same. In a separate synthetic GTX 1070 harness, RGBA and BGRA at 65x3 and 1x1 matched every active byte and decoded pixel plus CPU guards; Windows CPU replay was 2/5 before and 5/5 after, and three integrated tests passed. No title capture or driver fault was reproduced. The separate physical harness was not merged.
- The launcher blocks a manual Recheck while another scan or installation is busy, preserving request tokens and the final post-install verification. It no longer labels an empty or mismatched runtime report as all verified. Windows exact-source Node fixtures passed all 14 cases; TypeScript noEmit passed. No UI was launched.
- The GPU report includes bare mesh and compute shader hashes under their intended categories even when no shader-name dictionary is loaded. The exact-source Rust and Python fixture passed 25/25, versus 14/25 previously; 14 controls were byte-identical. This fixes labels, not frame performance.
- README clarifies that PrepareOnly does not apply settings; GPU timing in the GUI uses 65 ms and Run-Pascal uses 70 ms. No quality, environment or launch defaults were changed.
- 740 GPU library tests passed, 68 were ignored; offline release diagnostics checked. Source-only update, no title, real launcher, game data, installation or binary release touched.

## Previous checkpoint (2026-12-14, fewer launcher reads and accurate readiness reports)

- Install All Missing no longer hashes an already complete package during the missing-only prepass. Incomplete packages, manual Repair or import, staging, and the final full SHA verification keep their previous behavior. Native in-memory Rust model: 5/8 before, 8/8 after; a synthetic partial FSR example did 57 to 31 total hash checks including the final scan. Two native launcher unit cases passed, no actual install or timing measurement.
- Diagnostic readback probes are discarded only for the queue whose timestamp clock cannot be used for that report. They do not carry into the next window. Native exact-source replay: 7/18 before, 18/18 after; seven unchanged controls were byte-identical. No scheduling or timing behavior was changed.
- The offline installation checker suggests launch commands only for the checked imported folder, not when no game path or only a one-off path was checked. Readiness codes and PortableOnly are unchanged. PowerShell 5.1 and 7 each passed 20 inert cases; the old misleading hint was reproduced.
- 737 library tests passed, 68 were ignored; offline release diagnostics checked. Source-only changes. No app, real installer, title, existing installation or distribution touched.

## Previous checkpoint (2026-12-14, staged alias, Present statistics, cache paths, NoMesh stamp parity)

- Canonical source-only Windows review group from a343cdc: NoMesh's pre-stage stamp check now agrees with the selector, including distinct conflicting stamps and exact case; only inert fixtures were checked. The prepare workflow was not executed.
- Present diagnostics record zero remaining wait when completion was already published at registration. This is not zero GPU time. Native Windows exact-source CPU replay: 4/11 old, 11/11 new; no actual swap chain or pacing changes.
- Pipeline cache paths keep the fixed hexadecimal digest inline. All eight Windows cache tests passed, including every initial byte and existing cache hits. A separate allocation model showed one fewer temporary 64-byte request per path; this does not establish a loading-time result or preserve executable-specific PSO manifests.
- The staged alias route rejects the D3D12 UINT64_MAX failure sentinel even when both queries report it. Existing zero/mismatch and valid-layout handling stay in place. Native CPU replay: 2/4 old, 4/4 new; two integrated tests passed. No invalid driver call was injected.
- Windows PowerShell 5.1 and PowerShell 7: 93 offline renderer cases each, with the old preparation guard rejected as expected. Full source gate: 737 passed, 68 ignored; offline release diagnostics checked. No title, UI launcher, existing installation or package touched.

## Previous checkpoint (2026-12-14, bound texture footprints and reuse pipeline holds)

- Texture upload planning rejects the documented invalid byte-count reported by GetCopyableFootprints before consuming its result. Placement alignment and the range-end addition are checked, without saturating; valid ranges keep their prior offsets and zero is not confused with the invalid sentinel. Three integrated CPU tests passed. A standalone numeric model reproduced three expected old failures and passed five fixed cases including control inputs. No invalid descriptor was sent to a device; this is a defensive fix, not a reproduced driver crash.
- Pipeline bookkeeping skips a duplicate hold lookup after the same PSO was already seen on this recording list. First reference retention, labels, list resets, replay and both sets' lifetime are retained. The analysis was informed by the public deVIant source audit, not by copying its settings, renderer or binaries. In three Windows CPU two-set fixtures, a batch of 128 transitions with four unique PSOs took 568–581 ns before and 369–378 ns after. Results with all-unique keys were comparable. That measures hash-set work, not draw or frame time.
- The selected source passed 735 library tests, zero failed, 68 ignored; offline release diagnostics check passed. The game, GUI and installed package were untouched.

## Previous checkpoint (2026-12-14, skip unnecessary shader parsing and preserve late present reports)

- The offline shader build's miss-form scanner skips include parsing when already-read UTF-8 text has no hash character. Include traversal when one is present, error behavior, timestamps, DXC and artifact identity are unchanged. Four focused Windows tests passed. Three optimized synthetic CPU runs on 108 already-loaded texts took about 18.8–18.9 ms before and 9.2–9.4 ms after; the smaller subset containing a hash was slightly slower. This is not a reduction in disk reads, build time or FPS.
- The NoMesh selector distinguishes missing, conflicting and single mismatched executable build IDs. Duplicate identical IDs and all accept/reject checks, including SHA verification, are unchanged. The old generic message was reproduced; both PowerShell versions passed 88 isolated offline checks with text stand-ins.
- Opt-in async Present reporting includes completed presents in windows with no new submissions, instead of carrying their timing into the next window. No dispatch, wait, cap or output format changed. Exact fake-time Rust replay improved from 4/10 to 10/10; the Python report and launcher reader were unchanged on independent synthetic inputs.
- Selected source: 732 library tests passed, zero failed, 68 ignored; offline release diagnostics check passed. The game, GUI and installed package were untouched.

## Previous checkpoint (2026-12-14, clarify cache roots and separate queue diagnostics)

- Launcher copy calls cacheDir the cache root, not its shaders subfolder; MeshEmu and NoMesh still keep separate caches. The current launcher source passed TypeScript no-output checking in isolation. No path, setting or default was altered.
- Opt-in submit-ahead diagnostics stop the list-taking clock before enqueue. Waiting for room and a possible inline submission no longer overlap that field. Existing output format, queue behavior, frame samples and settings are unchanged. In a separate native Rust fake-clock fixture, 5 of 10 baseline cases already passed; all 10 passed with the correction. This is diagnostic correctness, not a performance improvement.
- Inert package coverage now confirms that a redirected shader root is rejected without enumeration, even in a bracketed non-ASCII path; the same normal directory passes. Sixteen checks passed in each of Windows PowerShell 5.1 and 7. No actual junction, installer or executable was used by this test.
- Selected source: 732 library tests passed, zero failed, 68 ignored; offline release diagnostics check passed. The game, GUI and installed package were untouched.

## Previous checkpoint (2026-12-14, correct upload cancellation and optional pacing)

- A texture worker's pending queue charge now survives the Reading-to-Read transition and is returned exactly once on cancellation. Released work cannot charge the next batch; the original 256 MiB admission bound, oversized-first rule, drain behavior and lock order remain. An independent native Rust model failed the same two old accounting cases and passed all four after the fix; three integrated CPU tests passed. No device I/O or actual streaming measurements.
- The opt-in plain-present FPS cap keeps the original deadline if the thread is delayed before it starts waiting. The guest clock, enabled settings and wake rebase are unchanged. Five integrated CPU tests passed. Fake-clock replays are evidence about the calculation, not about actual Windows wait time or FPS.
- Offline shader preparation drops the original input after the selection policy and drops the owned translation before returning the worker slot. Code paths and counters are preserved. Two native old tests failed for the expected reasons; all 15 native CPU preparation tests passed with the fix. No measured RSS or time claim.
- The launcher tooltip distinguishes a 2 GiB free-RAM cutoff from reserving memory and describes conditional MVFG prewarm. TypeScript no-output check passed; no control defaults changed. 732 library tests passed, zero failed, 68 ignored; offline release diagnostics check passed in the selected tree. Game, GUI and installed package were untouched.

## Previous checkpoint (2026-12-14, reuse CPU mip staging metadata)

- The texture staging path retains its existing vector of footprints when all work stays on CPU, and reuses the same allocation with stable order when compute takes some pieces. Compute sees original offsets; CPU offsets are repacked only after a piece actually moves to compute. Two exact Windows CPU tests cover all selection masks, disabled compute/hash cases, empty selection, alignment and allocation identity.
- Full CPU texture rows borrow the immutable mip layout instead of cloning its mip table for each slice. Partial reads still use an owned, relocated layout; byte and padding results are unchanged. The old pointer-identity check alone failed, and all three exact native CPU cases pass with the fix.
- Independent optimized CPU microfixtures repeated three times. Eleven placement records took 307–313 ns before and 62–64 ns after per synthetic batch. In a separate six-slice tiled array fixture, layout selection plus detile took 730–743 vs 653–665 ns per slice with identical output; the partial case is unchanged in intent and no speed claim is made for it. Not title FPS or measured loading time.
- The combined source passed 728 library tests, zero failed, 68 ignored; offline release diagnostics check passed. The game and UI were not launched. No backend defaults, driver, existing installation or saves changed.

## Previous checkpoint (2026-12-14, correct telemetry and skip redundant preparation work)

- Capture diagnostics keep slot-exhaustion misses with the draw they belong to. Two Windows CPU tests reproduced cross-frame miscounting and all four diagnostics-only tests passed after correction. The capture limit, GPU work, and text format are unchanged.
- The launcher accepts FPS and frame time as a finite pair from the same real host sample. A pacing limit no longer overwrites the readout. Verified with four inert Node tests and the local TypeScript no-output check. No whole-window aggregation or FPS multiplier added.
- Portable re-packaging with -SkipBuild reads the core executable's build stamp once instead of twice before archiving; launcher and final ZIP validation remain. The inert old/new fixture confirmed one fewer core read in PowerShell 5.1 and 7. A normal build is unchanged.
- The launcher skips the final-key index when rewriting with no edits. Three in-memory Windows tests kept the same cleanup, comments, duplicates and UTF-8 BOM/newline handling. No timing or actual settings modification.
- 723 library tests passed, zero failed, 68 ignored; offline release diagnostics check passed. The game, GUI and installer were not run; installed package and data remain unchanged.
- Offline reproduction: pass a full 40-hex commit to portable-report --expected-commit (only the first 12 hex digits are embedded/compared). For inert packaging, use scripts/tests/build-release.ps1, scripts/tests/test_check_install.ps1 and scripts/tests/test-renderer-selection.ps1, not the historical release build command. Exclude draw::corner_test::mesh_proxy_counted_draw_preserves_counts from ordinary test loops: it needs the separate reviewed MeshEmu fixture and helper.

## Previous checkpoint (2026-12-14, bound staged BGRA8 readback to its copied region)

- Staged 2D copies now use their actual mip/box dimensions for compatible BGRA8 UNORM, typeless and sRGB (DXGI 87/90/91). RGBA8 behavior is retained; BGRX8 and other families stay on the original path. This changes neither format nor state, and keeps the guest's row pitch.
- The original CPU regression planned 780 bytes for a six-pixel copy that should land 24. Four exact CPU controls passed with the fix, including all relevant family combinations and fallback checks. Three separate opt-in hardware harnesses on GTX 1070 (28 to 28, 87 to 87, and 90 to 91) matched all 848 bytes of their private landing buffer, including padding and both guards, through repeated full/subregion delivery.
- 723 library tests passed, zero failed, 68 ignored; offline release diagnostics check passed in the selected tree. These are isolated synthetic copies, not a game run, FPS measurement, or an installed build update.

## Previous checkpoint (2026-12-14, clarify portable checks and stale shader overrides)

- The offline portable report now rejects repeated target and expected-value options before reading the destination. This prevents a contradictory expected digest, commit or path from being silently replaced by the last argument. The report schema and normal single-option behavior are unchanged. The old CLI returned a false success in synthetic conflict cases; all 18 fixtures passed in Linux and Windows with the fix.
- If the configured shader replacement directory is stale, both launcher preparation paths now retain the original cause and add the effective path plus Settings -> Advanced -> Shader Replacements Folder. One exact Windows CPU test exercised both paths without starting a process or creating a cache. GUI not opened.
- Selected source: 721 library tests passed, zero failed, 66 ignored; offline release diagnostics check passed. Existing installation/configuration unchanged. No in-game FPS result.

## Previous checkpoint (2026-12-14, verify diagnostics and portable MeshEmu packaging)

- Frame CSV uses Rust-compatible half-up rounding when P95/P99 lands exactly between two sample indices. Two prior expected failures; six Python tests passed on Windows. The CSV schema and FPS calculation are unchanged.
- Launcher diagnostics preserve the complete direct DXGI exit status for device removed/hung. One exact CPU harness checks both status codes. The GUI was not opened.
- The portable-only MeshEmu ZIP preflight rejects a missing, empty or nested-only shader replacement set; the official MeshEmu portable artifact requires a nonempty root DXIL. Full installation checks and NoMesh are unchanged. Fifteen checks passed in each of Windows PowerShell 5.1 and PowerShell 7.
- Selected source: 721 library tests passed, zero failed, 66 ignored; offline release diagnostics check passed. The game and launcher were not started; this does not establish in-game performance or visual parity. Existing installation/configuration unchanged.

## Previous checkpoint (2026-12-14, keep short sparse tile runs in the scratch buffer)

- The temporary sparse tile coalescer keeps up to four output runs inline and grows normally when necessary. Sorting, exact runs, mapping order, D3D12 argument arrays, resource ownership, and budgets do not change.
- Two integrated CPU cases passed. The standalone optimized CPU excerpt matched all 14 cases with 12 -> 4 heap-backed finished scratch lists and repeated seven-block ABBA timings over 12 input patterns three times. For one mapped run the isolated timing was about 47–48 -> 6 ns per group; spill cases also improved in this fixture. These are isolated vector operations, not D3D12, frame time, or FPS.
- 721 plain GPU-library tests passed (66 ignored), and the offline release diagnostics check passed. The game, launcher, installed package, profiles, and graphics defaults were unchanged.

## Previous checkpoint (2026-12-14, stream small shader source candidates during offline preparation)

- Small files up to one MiB no longer build a temporary list of shader sources. Keep the same file reads, packed-first then raw byte order, recognized formats and downstream de-duplication, while respecting the consumer's first refusal before parsing additional entries. The existing windowed scan shares the visitor without changing its ranges.
- Two exact Windows CPU-only test cases exercised every short-output prefix, both packed and raw sources, damaged packed data, and the previous queue probe controls. 720 plain GPU-library tests passed (65 ignored) along with the offline release diagnostics check. This removes temporary storage, not a measured game or preparation time gain.
- No existing game files, installed cache, launcher, or graphics defaults were used or changed.

## Previous checkpoint (2026-12-14, replace only an unsent mip readback list after Close fails)

- The private DIRECT list used for texture reads is not reusable after a failed Close. Before any submission, release that list and then its allocator. The next request can lazily build a replacement with the same retained fence/event. Keep the original error, do not immediately retry, and do not change Reset, Cast, submission or post-submit safety behavior.
- CPU-only tests reproduced retained unusable pair state under the old policy, now validate list-before-allocator release and subsequent recovery with fake objects. The two exact targeted cases passed, as did 720 ordinary GPU-library tests (65 ignored) and the offline release diagnostics check. No real D3D12 failures or driver resets were induced.
- No game/launcher was opened. Existing installation, package, profiles, and graphics defaults were unchanged.

## Previous checkpoint (2026-12-14, avoid overlapping validation of held shader bytes)

- When two warmup sweeps meet the same populated DXIL slot, only one checks that copy against the cache before shedding it. Ordinary readers remain independent; existing lock is released before I/O, and an unavailable, mismatched, or interrupted probe preserves bytes for a later retry. The compiler key and cache format are unchanged.
- Windows CPU fixture reproduced two overlapping checks and exactly one release on the old branch; three targeted cases now pass, including the x64 slot size comparison. 719 plain GPU-library tests passed (65 ignored) and the offline release diagnostics check passed. Duplicate call count is proven only in the fixture, not wall-clock or FPS improvement.
- No existing cache, game, launcher, installed package, or graphics defaults were used or changed.

## Previous checkpoint (2026-12-14, optionally compare the portable MeshEmu proxy hash)

- The trusted local portable-report script can compare the fixed MeshEmu d3d12.dll with a caller-provided SHA-256 using --expected-proxy-sha256 HEX. Without that argument the DLL is not inspected and the existing JSON is preserved. With it the extra result is match, mismatch, or unknown. The two-pass bounded read can detect inconsistent input; it does not authenticate a signature, establish provenance, or verify game compatibility.
- The 16 Windows Python cases used inert files only, including identical-length mismatches, missing DLL, reparse metadata, and uncertain reads. The ordinary 716 GPU-library tests passed (65 ignored) along with the offline release diagnostics check.
- No installed files, game, launcher, renderer profiles, or graphics defaults were opened or changed.

## Previous checkpoint (2026-12-14, skip irrelevant memory probes during offline preparation)

- Offline shader preparation skips a system memory probe when admitting the first active job, and when calculating the queue budget for pools of at most two workers. Their decisions cannot change with the probe result. Keep the pressure query for every other affected decision, without caching or changing memory limits, mutex order, or accounting.
- The fresh native CPU test verified budgets, changing pressure, FIFO, EOF and counted probes with 64 synthetic jobs at one, two, and eight workers. This counts queries, not elapsed shader preparation, frame times, or FPS. 716 plain GPU-library tests passed (65 ignored) along with the offline release diagnostics check.
- No game/launcher was opened. Existing installation, package, profiles, and graphics defaults were unchanged.

## Previous checkpoint (2026-12-14, report dropped mip texture counts and bytes together)

- Diagnostics sample dropped mip texture counts and bytes together with the existing mip store lock. This prevents a final drop from being reported without its bytes when another sample cuts between the increments. Other counters, budgets, cadence and allocation behavior are unchanged; no new lock was added.
- The fresh diagnostic harness passed four CPU cases, including the split sample regression without GPU work. 716 plain GPU-library tests passed (65 ignored), and the offline release diagnostics check passed.
- No game/launcher was opened. Existing installation, package, profiles, and graphics defaults were unchanged.

## Previous checkpoint (2026-12-14, verify rejected command-list resets stay local)

- Added a CPU-only regression for the existing behavior: Reset and ResetX with no allocator do not abandon either queued command recording. A later valid cancellation affects only the intended recording. The same outcomes hold for either decode order, with no GPU waits, timers, or fake COM objects.
- The isolated exact new fixture passed. 716 ordinary GPU-library tests passed (65 ignored) and the offline release diagnostics check passed. Only test source and this handoff changed; it is not a new runtime fix.
- No game/launcher was opened. Existing installation, package, profiles, and graphics defaults were unchanged.

## Previous checkpoint (2026-12-14, preflight each renderer shader cache directory)

- The portable renderer selector checks its own fixed cache/shaders child after checking the parent, before publishing a profile. Missing or empty directories remain allowed; existing files, visible reparse points, or source markers are refused. This is path preflight, not validation of shader content or protection against simultaneous changes.
- In both Windows PowerShell 5.1 and PowerShell 7 the old selector accepted a blocked shader-cache child; the new version passed 85 selector and 11 installer checks per shell, with inert files only. The 715 ordinary GPU-library tests passed (65 ignored) along with the offline release diagnostics check.
- No game/launcher was opened. Existing installation, package, profiles, caches, and graphics defaults were unchanged.

## Previous checkpoint (2026-12-14, verify deferred copy ordering on physical GTX 1070)

- An opt-in ignored test covers three natural command chunks, close, and actual deferred upload/readback ordering. A physical GTX 1070 produced all 932 expected bytes (including guarded edges); the dependent CPU tail after the snapshot ran exactly once. No intentional GPU wait gate and no title workload. The separate offline test process used a reviewed signed Microsoft Agility core and bounded dispatch completion.
- 715 standard GPU-library tests passed (65 ignored), the targeted native test passed separately, and the offline release diagnostics check passed. Only test source changed besides this handoff. This does not measure FPS, scheduling frequency or game compatibility.
- Existing installation, launcher, package, profiles, and graphics defaults were unchanged.

## Previous checkpoint (2026-12-14, clarify offline device and package diagnostics)

- Offline shader pipeline preparation and translation now fail if the device used by joined workers reports removal after actual pipeline checks. Skips and ordinary per-pipeline refusals on a live device are unchanged. The launcher can show exit 1; for the precise HRESULT find the D3D12 device removed line in Console > Shaders > ERR or logs/launcher.log [stderr]. Exit 1 alone does not establish device removal.
- Optional portable-report checks plausible UTC stamps and re-reads both files for consistent hashes, bounded to 128 MiB per file per pass. It does not prove atomicity, provenance or authenticity. Missing DXGI texture-budget samples are now marked not reported, not falsely shown as genuine zero.
- Windows independent checks: 2 inert device-health/exit tests, 12 portable-report unit tests including two baseline false accepts, and 3 CPU DXGI formatting tests. Exact changed blobs were matched against the tested revisions. 715 standard GPU-library tests passed (64 ignored), and the combined offline release diagnostics check passed.
- No simulated or deliberate removal of a physical device, real package file inspection, game/GUI launch, refresh of installed binaries, or graphics defaults change.

## Previous checkpoint (2026-12-14, avoid early notifications for a lone progress waiter)

- Deferred command recording notifies a lone external progress waiter when its requested chunk arrives, or on close. Overlapping waits preserve the previous conservative notifications until the group drains. Worker handoff conditions, ownership and timeout checks stay as before.
- The fresh isolated thin test harness passed 41 CPU cases (2 ignored), including deterministic notification decisions and concurrent progress/close. Four synthetic completions notify twice rather than four times for target three; that counts calls, not OS wakeups or measured title performance. The ordinary 715 GPU-library tests passed (64 ignored), and the offline release diagnostics check passed.
- No game/launcher was opened. Existing installation, package, profiles, and graphics defaults were unchanged.

## Previous checkpoint (2026-12-14, omit unrequested Pascal miss shader from ZIP)

- Packaging now leaves aside stale staging outputs when their source no longer requests a Pascal miss variant. Required variants still need a present, fresh file and intact direct includes. No staging files or existing distribution files are deleted.
- A temporary ZIP fixture reproduced the extra entry in both PowerShell 5.1 and 7. Both then passed with the six exact intended entries, keeping the inert orphan input unchanged. The ordinary 713 library tests passed (64 ignored), and the offline release diagnostics check passed.
- No package release, game or launcher run; no real installation, cached shaders, or graphics defaults were changed.

## Previous checkpoint (2026-12-14, retain reached signal for active queue waits)

- A fence can rise and fall within one pass. An already-active FIFO head now remembers that it reached its target using its own fence slot. Later and still-blocked waits do not inherit an earlier signal. The slot is retired before dropping the held fence reference, including forced draining and queue release. Low active heads pay one mutex recheck per drain; this is a stability fix, not a measured FPS gain.
- Old source reproduced the CPU-only missed pulse across 0 -> 9 -> 3 after safe cleanup. On the candidate five exact cases passed in each of two release modes (10 total), including no retroactive notification, slot reuse, lifetime, reverse chains and existing CPU waits. 713 unit tests passed (64 ignored), and the offline release diagnostics check passed.
- No actual device removal, GPU wait benchmarking, game launch, or changes to the existing package and graphics defaults.

## Previous checkpoint (2026-12-14, report geometry on resource-local grids)

- The optional geometry diagnostic now counts prospective 64 KiB, 256 KiB, 1 MiB and 4 MiB chunks from each buffer's start, like sparse spans. Misaligned absolute reservations no longer add or hide a modeled chunk. This is not a change to allocations, resource lifetime or actual VRAM consumption.
- Three diagnostics CPU fixtures passed on Windows (shifted base in both directions, separate/large resources, and replacement boundary). 711 plain GPU-library unit cases passed (64 ignored), and the offline release diagnostics check passed.
- No game/launcher was opened. Existing installation, package, profiles, and graphics defaults were unchanged.

## Previous checkpoint (2026-12-14, reject empty MeshEmu proxy)

- The installer check refuses an empty or unreadable local MeshEmu d3d12.dll in both file-only and full modes. A different nonzero length is still informational, not file authentication. The selector still defaults to MeshEmu and never silently switches to the adjacent NoMesh variant.
- Both Windows PowerShell 5.1 and PowerShell 7 reproduced the old successful exit on a zero-byte fake DLL, then passed 11 install checks and 71 selector checks on inert fixtures. 711 GPU-library unit cases passed (64 ignored), and the offline release diagnostics check passed.
- No installed files, game, launcher, or renderer profile were opened or changed.

## Previous checkpoint (2026-12-14, reuse first bounded pin buffer)

- The thin command-recording front adopts its first nonempty pin vector only when the destination owns no allocation and the incoming capacity is at most 128 entries. Other buffers are appended as before. Pin ordering, duplicates, publication, and reference lifetime are unchanged.
- Windows: 711 GPU-library unit tests passed (64 ignored), the offline diagnostics release check passed, and both pin cases plus six scheduling tests passed in the isolated candidate. Three paired standalone CPU-vector runs showed less CPU work (e.g. roughly 245–247 to 190–195 ns for eight draws worth of synthetic integer pins); no rendering, COM workload, or whole-game FPS was measured.
- No game/launcher was opened. Existing installation, package, profiles, and graphics defaults were unchanged.

## Previous checkpoint (2026-12-14, report window-copy generations)

- Validated source ed6a161d012b4c68abe3b662f150e3d7cb5c904a. Windows GPU library 709 passed, 63 ignored, zero failures; offline release diagnostics check passed.
- In an existing opt-in diagnostic report, count newer copy IDs at exactly matching window spans against up to four previous reports. History is capped at 2048 spans per report; oversized intervals are skipped with an explicit label. No per-draw operations, raw addresses in the new output, or runtime changes with diagnostics disabled.
- Two synthetic diagnostics tests checked repeat refresh, changed generations, different spans, aging and overflow. This distinguishes observed copy replacement from repeat use; it does not identify eviction, pressure cause, or physical memory freed. No allocation, shader, driver, quality, existing install, Gemini, game, GUI or release change.

## Previous checkpoint (2026-12-14, retain completed fence waits across rewinds)

- Validated source caa5fb69ca3bd1a8916b8486182660c1c79a4fa1. Windows GPU library 709 passed, 63 ignored, zero failures; offline release diagnostics check passed.
- A blocking null-event fence wait now registers before settling submitted work and remembers its own completion under the existing waiter lock. The 0 to 9 to 3 sequence satisfies an already pending wait for 8; a new wait for 8 after the rewind sees 3 and still waits. No global maximum, queue order or existing fast path replacement.
- The old implementation reproducibly timed out in the bounded CPU test, which released and joined the blocked thread before exiting. The fixed version used a separately compiled test executable with the new sentinel confirmed, and passed all 14 fence tests, including non-null events, concurrent rewinds and slot reuse. The synthetic sequence did not require a GPU submission, driver error or game hang. Cost limited to slow waits: reserved slots under the same lock, reused, and an added vector header per fence.
- No title, GUI, installed file, driver, quality default, Gemini or binary release touched.

## Previous checkpoint (2026-12-14, optional read-only portable version report)

- Validated source 38bad304b0636cedb2cb457cd229642a394e51ff. Windows GPU library 707 passed, 63 ignored, zero failures; offline release diagnostics check passed.
- From the trusted source checkout, scripts/portable-report.py can compare explicitly supplied local MeshEmu copies of vodka.exe and vodka-launcher.exe without executing them. It compares full embedded build stamps, a supplied commit prefix, and optionally trusted reference SHA-256 values. Matching stamps alone do not authenticate the binaries or prove launch readiness. No automatic discovery, configuration changes or package workflow changes.
- Nine synthetic Windows unit tests and three inert CLI cases validated match, modified hashes and unknown input. The existing user installation was not read by this tool, altered or started.

## Previous checkpoint (2026-12-14, reuse one CPU job vector per MeshEmu thread)

- Validated source 9e8beb986b114c49e22aa7c5641bb54f6bd30989. Windows GPU library 707 passed, 63 ignored, zero failures; offline release diagnostics check passed.
- Reuse one cleared and capped CPU Vec of jobs per thread. No GPU address, resource, list, fence ticket or COM hold persists in the spare. The restored buffer starts with no entries or lookup links; simultaneous nested records own separate vectors.
- At 32 jobs, three optimized standalone CPU microbenchmarks reported 128–130 ns/batch before and 79–80 after, with 24/24 lower pairs each. Explicit Vec creations/growth after warmup were zero in the new measured arm; not a system-allocation trace or FPS result. Also tested 1/8/33/128/256.
- Full harness passed six MeshEmu CPU tests and GTX 1070 corner reset plus separate DIRECT and COMPUTE grow/submit/reset readbacks. Source idea adapted narrowly from bymsec/victory-rx580 3e1b520546dcba80daed77aed264bff1b796fa22, not its graphics bindings, assets or defaults.
- No game, GUI, installation, driver, Gemini, release or binary changed.

## Previous checkpoint (2026-12-14, report memory holdings and graphics refusals)

- Validated source 0bbb506659ccafb6e41425415256996afc0f9614. Windows GPU library 705 passed, 62 ignored, zero failures; offline release diagnostics check passed.
- The periodic memory summary includes default/shared live aligned bytes and retained heap bytes from existing counters. They are allocator accounting, not physical free VRAM; policy, memory limits and copies are unchanged.
- The existing final graphics E_INVALIDARG report records whether the selected pixel shader declares barycentrics, only after applicable retries. Unknown or invalid metadata is not interpreted as lack of requirement. This is diagnostic information, not a diagnosis of a driver rejection or a change to GPU support.
- Passed single slab accounting test, two pixel feature decoding tests and two existing retry tests in isolation, using no game data. No launch, binary artifact, setting or installed package change.

## Previous checkpoint (2026-12-14, portable MeshEmu path preflight)

- Validated source 477443eb594c28a2c073bc32a74893f3e35a1627. Windows GPU library 702 passed, 62 ignored, zero failures; offline release diagnostics check passed.
- Check MeshEmu's expected title data directory before preparing the profile. A regular file or a source-tree marker at that path is refused without listing or changing its contents. NoMesh paths remain separately validated.
- Plain relative roots resolve against the local FileSystem provider, fixing a reproduced Windows PowerShell 5.1 error when the parent path has brackets. Relative roots from a non-filesystem provider are refused. Existing absolute-path and item/reparse checks stay in place.
- 68 offline cases passed separately in Windows PowerShell 5.1 and PowerShell 7, including read-only custom profiles and synthetic stale directories. No executable ran, no desktop installation or launch default changed.

## Previous checkpoint (2026-12-14, fewer CPU locks in MeshEmu scratch)

- Validated source dad1f59786c697821bca6029a869792f00b08f8c. Windows GPU library 702 passed, 62 ignored, zero failures; offline release diagnostics check passed.
- The indirect scratch cursor lives with the per-list resource under one lock instead of three lock acquisitions. A new recording ID starts at zero; a failed reservation does not consume space; the displaced resource stays alive through list completion. No submission order, fence or quality change.
- Real GTX 1070 isolated DIRECT and COMPUTE tests each submitted on their own matching queue, removed external references, and checked both sides of 64 to 128 KiB growth and reset against the private completion marker. These are separate valid queues, not cross-queue simultaneous use. Also passed pure failure/retry, actual list retention, and existing corner reset fixtures.
- Optimized component CPU ABBA/BAAB on i5-9400F, same prepared D3D12 buffers, no work submission: 63.28 to 35.94, 64.06 to 40.62, 63.28 to 37.50 ns/reservation, with 24/24 lower pairs in each of three test processes. This is not a frame-time or whole-game FPS result.
- No installed binary, application/launcher execution, profile, driver, quality default, Gemini or binary release touched.

## Previous checkpoint (2026-12-14, refuse incomplete Pascal shader packages)

- Validated source e1311c1f45c65bab25939bc42fc9fa251068bd8a. Windows GPU library 701 passed, 58 ignored, zero failures; offline release diagnostics check passed.
- The packager now detects missing required miss DXIL using source and direct local quoted includes, even when building is skipped. It also reports a missing include even if both cached outputs still exist. The fixture verifies existing DXIL and the previous ZIP/folder stay intact on rejection.
- Both PowerShell 5.1 and 7 reproduced each omission with the previous scripts and passed after the fixes using temporary dummy inputs. This was not a release build or installer launch. Runtime/default selection and user installation unchanged.

## Previous checkpoint (2026-12-14, verify the production Pascal shader selector)

- Test-only selection d89f1edc68b773d6ac331424296abaea32a8c856. Windows GPU library 701 passed, 58 ignored, zero failures; offline release diagnostics check passed.
- Read the existing compiled shader-replace archive. The inline production selector (the one present in main, not the experimental module split) chose the exact full and miss file names for eleven compute shaders, including the five interface-backed ones, all 22 DXIL program headers reporting CS 6.6. Does not initialize the host, execute shader bytecode or establish GPU capability or performance.
- Production selection and settings unchanged. No title, GUI, binary release, desktop installation, driver or Gemini touched.

## Previous checkpoint (2026-12-14, VRAM warning continuity and stale NoMesh files)

- Validated source e44cb572625f6760b85f8df2c1c8aac4cf965007. Windows GPU library 701 passed, 57 ignored, zero failures; offline release diagnostics check passed.
- A missing DXGI sample no longer re-arms the one-time warning when the next valid sample remains above budget. A valid below-budget observation still re-arms it. No change to memory limits, allocations or periodic logging policy. Isolated diagnostic test passed.
- Added three offline selector checks: stale nested NoMesh blobs cause refusal, an independently verified MeshEmu remains available, and a similarly named warm cache file stays untouched. Existing selector behavior/defaults unchanged; 59 cases passed in each PowerShell edition.
- No game, GUI, binary release, desktop installation, settings, driver or Gemini change.

## Previous checkpoint (2026-12-14, texture diagnostics and archive feature checks)

- Validated source caf1e8ab1559042fa4ce34ced5dff365973fa6d3. Windows GPU library 700 passed, 57 ignored, zero failures; offline release diagnostics check passed.
- Preserve nine texture activity counters in the memory report when DXGI has no budget snapshot. The isolated diagnostic fixture covered missing data and recovery; allocation policy and thresholds unchanged.
- Query-only BC1 fixture on GTX 1070: two slices, bases 0 and 512 match guest/native. With base 64 host returned offsets [64,576] and total 800; guest returned [512,1024] and 1248. No commands were submitted and no production footprint behavior was changed.
- Archives: 11 full shader files declare inline ray tracing support, their 11 miss partners do not. This checks only feature declarations, not commands or pixels. The exploratory CS 6.6 selector test from an unselected module layout was not ported as-is.
- No game launch, GUI, binaries, desktop installation, settings, driver or Gemini changes.

## Previous checkpoint (2026-12-14, CPU and Pascal archive verification)

- Test-only selection b3a7881249b6b28ebaecb82a86a4674ef07a9cfd. Windows GPU library 699 passed, 56 ignored, zero failures; offline release diagnostics check passed.
- CPU preflight parser tests passed. On i5-9400F, read the marker in the existing v3 runtime as PE data, and verified the independent tiny baseline fixture as data had no marker. No inspected PE was executed; no legacy full-runtime claim.
- The Rust launcher test harness (not the launcher itself) passed 3 CPU-policy cases and the standard-updater NoMesh guard. A placeholder frontend asset in the isolated test tree allowed Rust compilation; this was not a GUI build or install.
- Official Windows SDK DXC and its sibling validator independently rebuilt and validated all 11 archived Pascal miss shaders, all byte-identical to the existing isolated copies. No replacement artifacts, renderer defaults, desktop installs or game launch.

## Previous checkpoint (2026-12-14, staged RGBA8 copy and portable profile)

- Validated source: 891684bb3da522441e3246175d4f5b3857247638. Windows larp-gpu library: 699 passed, 56 ignored, zero failures. Offline release diagnostics check passed.
- Staged non-owned single-sample 2D RGBA8 readbacks now use the effective copy rectangle for GPU rows, while keeping the guest row pitch. GTX 1070 synthetic 65x3 full then 3x2 partial from source (3,1), repeated: all destination bytes matched, including untouched bytes and row padding. This checks correctness, not a game or FPS change.
- Reject a sparse pager window smaller than one page before reserve; exact CLI test passed without reaching the application entrypoint. First portable profile uses same-directory temporary output and a no-overwrite move. Both PowerShell editions passed 56 offline cases; no backup/recovery guarantee after an abrupt power loss.
- Launch default and renderer choices unchanged. No title, GUI launcher, install, saves, driver, Gemini, or binary release touched.

## Previous checkpoint (2026-12-14, fewer retries and safer GPU bookkeeping)

Validated source revision 2e6a7ead7752e762548d1381d7c96517c7d109a7:
698 Windows GPU library tests passed (55 ignored), and the offline release
check with diagnostics passed. Use the separate MeshEmu and experimental
NoMesh runtimes as before; neither was launched.

- Take the completed list's deferred readback work under one lock, then
  release it before mapping or writing. Replay rows are retained.
- Recompute an elastic pager shrink using actual usage under the existing
  pager lock before applying it. Budget limits and presets are unchanged.
- Stop pipeline retries for terminal device-loss errors and after a cached
  fallback is found. Preserve the existing out-of-memory retry policy.
- Add no-launch checks that refuse a NoMesh marker in the MeshEmu folder;
  53 offline cases passed in each PowerShell version.

Targeted tests covered both readback build modes, the late two-page
handoff, injected retry outcomes, and five real GTX 1070 snapshots. These
tests do not measure game FPS, reproduce a real driver loss, or update
the installed package. Do not start the title or its GUI launcher.

## Previous checkpoint (2026-12-14, additional Pascal regression tests)

Validated source revision 6734b2432fd6fa43a3d14565cacd609801a85c74:
694 Windows GPU library tests passed (55 ignored) and the offline release
check with diagnostics passed. This update adds tests only.

- A separate GTX 1070 readback fixture kept five 64 KiB snapshots alive
  before the first CPU landing, including an uncached fifth buffer. Every
  byte and the delivery order matched; only four slots remained cached.
- A local MIP fixture treats an unknown memory budget and a reported zero
  as distinct cases. It verifies pending-drop accounting as the budget
  returns, including the exact reserve boundary, without allocating GPU
  memory to simulate pressure.
- A pinned MeshEmu fixture compared individual draws with fixed groups of
  7 and 22 across a table edge. Both matched the input-assembly counts
  11136 and 51552, including empty slots. This does not enable batching,
  establish title performance, or validate arbitrary producer inputs.

Keep MeshEmu and Balanced as defaults, NoMesh separate and experimental.
Do not start the title or its GUI launcher. No executable, installation,
settings, or desktop shortcut was changed.

## Previous checkpoint (2026-12-14, Pascal shader fallback)

Validated source revision 78345c17c54ac60c8c3a9b61547b9b7114657f08:
693 Windows GPU library tests passed (54 ignored), and the offline release
check with diagnostics passed. Normal settings and the existing desktop
installation were not changed.

- On a quad fallback, generate the depth-only pixel shader from the same
  translated vertex or mesh stage selected for the retry. Reuse matching
  shader bytes only within that build. On a GeForce GTX 1070 with
  synthetic vertex shaders, both matching D3D12 PSOs linked; the original
  register mismatch failed with E_INVALIDARG. No title draw was tested.
- Scope each GPU readback mismatch warning to the lifetime of that
  readback object. Two pending 64 KiB snapshots on a GTX 1070 reached
  the CPU in order with all bytes matching.
- Add a test of the sparse reserve grace period and five additional
  selector cases for invoking the source script against a separate release
  root. Both PowerShell editions passed all 51 offline selector cases.
  The fixture cannot start the launcher.

Keep MeshEmu and Balanced as defaults and NoMesh separate and experimental.
Do not start the title or its GUI launcher. Fixed-count draw and the
fifth uncached readback are separate synthetic experiments, not FPS
measurements or newly enabled runtime features.

## Previous checkpoint (2026-12-14, staged shaders and renderer selection)

Validated source revision 027a4bf81deacf72ac6ef10820b2eb57de42c1b6:
689 Windows GPU library tests passed (52 ignored) and the offline release
check with diagnostics passed. All eleven active miss shaders in the
custom release output matched fresh canonical files and their ownership
snapshots by SHA-256. No unfinished snapshot was present.

- Stage required miss shaders next to Cargo binaries. Preserve unknown
  files and edited copies, and recover an interrupted publication only
  when a stored snapshot proves ownership. Missing includes must not prune
  the last good copies. Five isolated staging tests passed.
- The source selector rejects a source-tree marker in writable cache or
  data roots before creating a configuration. All 46 offline cases passed
  in each of Windows PowerShell 5.1 and PowerShell 7 using a no-launch
  fixture. No desktop launcher or existing config was changed.
- Coalesce consecutive idle records for exactly the same sparse chunk
  without changing its grace period. Readback regression tests cover a new
  writer arriving during a drain and comparison after grouped GPU writes.

Keep the MeshEmu and Balanced defaults and the isolated NoMesh option.
No installer/package was released, and the title and UI launcher were not
started. The offline checks do not establish title FPS or visual parity.

## Previous checkpoint (2026-12-14, queue and upload edge cases)

Validated source revision eeb5adc194f8632acdd9f207e8fef20991e631d4:
686 Windows GPU library tests passed (52 ignored); the offline release
check with diagnostics passed. Temporary checkouts and tests did not start
the title or its GUI launcher.

- A private frame-generation pacer that cannot start leaves normal Present
  enabled. If a native relay fence reports device removal, the relay cannot
  publish guest operations as completed. A separate GTX 1070 test covered
  the normal fence, prefix publication, and eventual drain; it did not
  simulate physical device loss.
- Preserve zero-area MeshEmu dispatches, refresh sparse snapshots after an
  abandoned bind, and reject overflowing texture copy spans before
  recording a command.
- Combine identical consecutive mip drop estimates without changing the
  eviction budget. Do not allocate copy scratch when a mip batch only
  publishes already-uploaded levels. The GTX 1070 Show-only oracle matched
  the expected levels; this is not an FPS result.

Keep the MeshEmu and Balanced defaults and the isolated NoMesh option.
Experimentation with shader stage publication, global DXIL sharing, and
draw aggregation was not included in this set. Installation, data, and
current desktop executables were not changed.

## Previous checkpoint (2026-12-14, binding and frame-generation overhead)

Validated source revision 9c732bca565f54583bdfacd38135ae89f6d7df37:
679 Windows GPU library tests passed (51 ignored), and the offline release
check with diagnostics passed. The separate exploratory GTX 1070 tree
a4fdf0a passed 14 targeted checks before integration.

- Bind an upload-backed root SRV with one block scan, preserving the
  null result when a matching upload exists but cannot allocate its view.
  The GPU fixture verified delayed bytes through graphics and compute
  root arguments across a list cut.
- Retain the small frame-generation FIFO allocation without changing
  frame order or deadlines. Report active MVFG using the correct label.
- Suppress only repeated, confirmed readback device-removal warnings.
  Do not retry a missing write allocation for verification in the same
  submission; later submissions and other objects remain eligible.

Keep MeshEmu, Balanced, and the isolated NoMesh option unchanged. The
test-only AMER count shader matched its oracle; it is not a production
replacement. Eight AO samples saved about 21% in one synthetic dispatch
but exceeded the edge error budget; retain twelve. The 8x32 SOURCE trial
changed synthetic total GPU time by less than 0.7% in no-zone controls,
so keep 4x64. No in-title FPS or scanout claim. Do not start the title or
GUI launcher. Existing desktop binaries and user settings were not changed.

## Previous checkpoint (2026-12-14, GPU readback and presentation)

Validated source revision 2bec902bcb348aca417e814f77f34f36eef7d6c7:
Windows passed 675 GPU library tests (50 ignored) and the offline release
check with diagnostics. MeshEmu, Balanced, and the separate experimental
NoMesh option remain unchanged.

- The readback registry retires overlapping writers outside the registry
  lock. It reserves their address ranges while they finish, then rechecks
  overlaps and the replacement baseline before publication.
- Deferred texture readback validates source and destination row spans.
  A failed middle row no longer prevents a later valid row from being
  copied, and the test checks a retry after the page is available again.
- Presentation accounting counts accepted DXGI S_OK Presents; MVFG
  generation counters join the other backends in diagnostics. The shown
  counter remains a software estimate, not verified display scanout.

The larger exploratory GTX 1070 tree 41a4a3c passed 33 targeted checks,
including D3D12 readback, and a separate two-queue MeshEmu fixture matched
120 out of 120 counted draw results. Neither the experimental SOURCE width
nor the sampler, heap-gap, cache, or frame-skipping experiments were
promoted. Existing desktop binaries, title files, settings, and save data
were left intact. Do not start the title or its GUI launcher.

## Previous checkpoint (2026-12-14, targeted GTX 1070 ports)

Validated source revision: 461226f73fb4f13054469e0a93adb9e1bffdc795,
based on 390c107. Keep MeshEmu and Balanced as defaults; NoMesh stays
separate and experimental. Do not start the title or its GUI launcher.

- Paging rejects an overflowing range before changing allocator state.
- Lazy shadow replay refreshes cascade state; a failed Darp readback cannot
  publish a partial landing as complete.
- Private frame-generation resize waits for pending work on either side.
  The hitch counters now retain copy totals across a one-second rollover.
- Aligned, write-combined upload reads can use AVX2. Unaligned and unsupported
  reads retain the scalar path; the change does not apply to readback memory.
- The AMER wind shader has a test-only contract and output oracle; it is not
  selected by the production renderer.

Windows: 669 GPU library tests passed (50 ignored in that run); the offline
release check with diagnostics passed. Separate D3D12 checks on a GTX 1070
passed for delayed frame-generation resize and the AMER wind shader. The
wind test reported 0, 4 and 2 changed elements out of 512, with all remaining
guards intact. The AVX2 and memcpy paths matched byte for byte in four
write-combined upload cases, 100 trials per path and case. Median times
(memcpy / AVX2) were 1.4 / 0.3 us for 32 x 8, 373.2 / 87.2 us for 240 x 512,
3.494 / 0.282 ms for 4016 x 256, and 4.274 / 0.249 ms for 4096 x 256.
These are synthetic transfer timings, not in-title FPS or image validation.

The existing desktop package is still 71ceec3. No package, game files,
settings, save data, driver profiles, or Gemini worktree state were changed.

## Previous checkpoint (2026-12-14, AURA source ports)

Reviewed AURA v1.0.3 at e0a28e2402cac47ba6907fdcc3ccfb3b68fc4e55 against
vodka-oldGPUs 71ceec3. Keep MeshEmu and Balanced as defaults and NoMesh
as a separate runtime. No AURA binaries, DXIL, configuration, save data,
trainer or driver-profile scripts were copied. Do not start the title or
its GUI without the maintainer changing that instruction.

- Reuse the warm manifest across safe runtime path changes; preserve the
  actual cache location and shader/runtime identities.
- Respect explicit software RT off values. Let the F10 control pause live
  XeSS generation on its existing swap chain; backend/multiplier changes
  still need a restart.
- Attach sanitized build and console context to crash reports. Only read
  the new complete record for the current Play child's PID.
- Tiered WDDM resource hints, plain Present pacing and bounded object detail
  require separate opt-in flags. See README. The last two change cadence
  and picture quality respectively; this is not an FPS claim.
- Leave the already-present NVIDIA USER_ZERO, native streaming-pool/backoff,
  alias heap priority, compilation guard, and GPU fence policies intact.

Verified code tree 5ffda36f7c8ef0552ae900e45692e5b580979768 on Windows:
652 GPU library, 315 HLE, 37 loader and 182 shader tests, plus 14 launcher
process tests, zero failures. The offline release core check with diagnostics
passed. On NVIDIA GeForce GTX 1070 three separate D3D12 checks passed:
priority off [0,0,0,0], on [1,2,1,0] (critical/elevated/low/failed)
with an alias that did not retag its heap, and async paging/fence reuse
with priorities on. These fixtures do not establish in-title visuals, frame
rate, live Intel runtime behavior or long-session stability.

The separate desktop launch package is still based on 71ceec3
(build ID 71ceec3839fc-20261213231633). It is not a build of this AURA
series. Existing settings, caches, game files and Gemini's worktree
were left intact.

## Previous checkpoint (2026-12-14, local candidate on 2b57296)

**Resume here.** Local main was 25 commits ahead of origin/main before this
uncommitted patch. Preserve the working tree. No branch, push, package,
installation, title or launcher run. Reply in Russian. Keep source and docs
in English. Read AGENTS.md, COORDINATION.md and the boundaries below. Check
git status -sb, git remote -v, both worktrees and parallel status files.
Gemini at dcaa8f9 has a dirty 43e24028d4a1faef pixel shader in the other
checkout. Leave it alone. Coordinate the six compute files below before
integrating any shader changes. Do not mix binaries, caches or raw logs into Git.

### What is in this working tree

- In shaders/replace, six additional compute miss forms guard 22 inline
  ray-query blocks. Hashes 6d7fe7745ab9c6d8, 559d9f0184e15fe3,
  a1b20bc47e3c9597, 17829ac71aab4e8d, afeea48bbb9913ad and e8c962358d862e3f.
  The miss paths retain downstream writes and initialized miss values.
  shader_replace.rs drops memory/fault roots only for miss bytecode whose PSV
  has neither slot. The build produced 11 miss DXILs including the old five.
  Miss means no ray occlusion. Image parity and actual selection in the
  title remain unknown. No quality preset or frame generation changes.
- host.rs pools fallback compare lists by actual queue type. On 10de:1b81
  with async compute and in-flight fetch, separate flags, tickets and 256
  compute readback slots cost about 18 MiB extra shared memory. Allocation
  failure or LARP_SPLIT_COMPARE=0 keeps the ordered shared path. Common
  copies and existing hazards still order. Global offsets and fallback
  publication remain shared. Leave LARP_GPU_TIMING unset for this path.
- Experimental LARP_MESH_MULTI=1 only on that adapter, off by default.
  list/thin.rs looks for 8 to 64 consecutive single mesh commands with
  identical signature and source, 12-byte stride, no count buffer or
  intervening commands. draw.rs declines unsafe states. meshemu.rs
  stably packs nonempty records and issues one counted ExecuteIndirect.
  Track multi_runs and multi_records in cardzones.rs. The existing scalar
  path now marks GPU work too. No proxy DLL changes.

### Evidence and reproduction

GTX 1070, synthetic checks only. Offline release cargo check for larp passed
both with and without --features diagnostics (warnings). Linked larp-gpu
library **635 passed, 0 failed, 34 ignored**. Seven ignored checks passed
in separate processes, including shader loading, three corner tests, queue
types, delayed queue events and independent readback. Compute finished
while graphics was gated. Both 64 KiB payloads and ticket counters matched.
Repeated queue type check with async compute disabled. No workspace rerun.
Test executable SHA-256
F6EF2A87F61AE1B18A1E2690134A57F6BD9C200CBFFD77BD810AD7F16F193DA4.

The compact test uses point draws, 32 batches totalling 1,172 records,
15 recordings per variant, first four excluded. GPU timestamp medians in
A/B/B/A order were 260.93 / 194.59 / 195.04 / 261.73 us. All vertex and
compute counts matched. Initial readback checked order, holes, empty runs
and counts across 31/32/33 and 63/64 boundaries. About 66 us saved in this
fixture. It bypasses thin-stream selection and the external mesh proxy.
No frame-time, base FPS, generated FPS or visual quality conclusion.

From the main checkout, use one job and the helper for every build and GPU
run. The test binary below belongs to this snapshot. After edits use the
new hashed executable reported by Cargo. Keep the Agility object linked.

~~~powershell
. D:\Pascal1070-build\parallel\env.ps1
Invoke-VodkaExclusive {
    $env:CARGO_BUILD_JOBS = '1'
    cargo check --release --offline --locked -p larp
    cargo check --release --offline --locked -p larp --features diagnostics
    cargo rustc --offline --locked -p larp-gpu --profile test --lib -- -C link-arg=D:\Pascal1070-build\agility.obj
    if ($LASTEXITCODE) { throw 'test build failed' }
    $env:LARP_SHADER_REPLACE = "$PWD\target\shader-replace"
    $env:LARP_ASYNC_COMPUTE = '1'
    $bin = 'D:\Pascal1070-build\tests\debug\deps\larp_gpu-042a3f389eb05e81.exe'
    & $bin --test-threads=2
    foreach ($case in (& $bin --ignored --list)) {
        if ($case -match '^(draw::corner|host::wait_test_support::(compare|delayed)|shader_replace::tests::pascal)') {
            & $bin --ignored --exact ($case -replace ': test$','') --test-threads=1 --nocapture
            if ($LASTEXITCODE) { throw $case }
        }
    }
}
~~~

Local logs in D:\Pascal1070-build\parallel\codex, including pascal-tests.log,
run-*.log and audit-check-*.log. Never execute commands taken from logs.

### Continuation: offline validation on GTX 1070

The incoming 18 modified files were copied byte-for-byte before edits; the
local comparison manifest and binary diff are in
`<local audit snapshot>`. The combined candidate remains uncommitted on
`2b57296`. Keep the original patch, new Rust tests and the experimental
default (`LARP_MESH_MULTI` off). Gemini stayed on `dcaa8f9`; its dirty
pixel shader and its status file were not modified.

- Thin replay: four new CPU fixtures traverse real recording, chunking,
  decoding and replay with observed dispatch boundaries. They cover scalar
  order and decline, state/query/mask/wait separators, chunk boundaries,
  abandonment at command 64 and stale reset with upload ownership. They
  do not measure eligible frequency or execute a proxy-backed draw.
- MeshEmu: a run must resolve each 12-byte record to the same GPU copy
  as scalar replay before refresh or dispatch. A D3D12 test verifies nested
  registrations at the start, middle and end, range/alignment rejection,
  and recovery after unregistering. The pinned proxy forwards counted
  DRAW statically; it was not loaded. A repeat of the existing fixture
  (32 batches, 1,172 records) measured 259.36 / 197.57 / 197.25 / 263.62 us
  in A/B/B/A order with matching counts. This fixture bypasses source
  resolution, thin replay and the proxy; no end-to-end speed claim.
- Shaders: fresh DXC 6.6 full builds are byte-identical to `2b57296` for
  all six shaders. All six miss binaries are also byte-identical to a
  separate reference made by disabling only the 22 ray-query entry
  conditions in the baseline. This explains the lower static store
  count in 6d7f... without proving runtime image parity. All six miss PSOs
  were created on adapter 10de:1b81 using synthetic root signatures.
  No dispatch of these six resource layouts or proof of binding in the
  title. The separate standard-versus-Pascal ambient fixture passed.
- Split comparison: reserve mandatory command lists before allocating
  optional readback buffers; keep fallback shadow references only when
  the base ring exists. No actual OOM injection. A new production submit
  and relay fixture passed in separate processes with `LARP_SPLIT_COMPARE`
  1 and 0, async compute enabled, GPU timing unset. Independent compute
  completed ahead of gated graphics only in split mode, a shared copy
  waited in both, the ticket counter wrapped, and all 257 payloads and
  subsequent slot reuse matched. The test recorded 2 fallback fetches
  with split (256 slots) and 1 without (1,024 slots).
- Keep full fence drain: GPU completion and removal of a queued item do
  not prove guest signal publication. A future narrow wait needs an
  explicit relay/guest publication proof, conservative fallback, and
  tests for rewinds, deadline, removal and fallback fetch dependencies.
  Keep the static submit threshold: existing logs show no relevant
  telemetry and the CPU microbench has no weights in the 256-511 band.
  A decision needs isolated 512/256 A/B/B/A windows, fixed count/parts,
  dependency controls, identical output, planner cost, blocked groups
  and end-to-fence latency; explicit off/report/overrides must win.

Linked library suite: **639 passed, 0 failed, 37 ignored**. Six isolated
D3D12 runs from that snapshot passed (including both split modes).
Test executable SHA-256:
`CB8E31EBFD2ACAA261512F09652753F11E2D3CCC7260962E9267A452E424BD95`.
Offline release checks for larp passed with and without diagnostics.
Offline release cargo check for the workspace with --all-targets passed.
The full workspace test suite was not run; the linked GPU tests are above.
Known linker warning LNK4098 remains. No title, launcher, package,
installation or push. No in-title stability, FPS or visual conclusion.

AI assistance: Codex, GPT-6.3 Astra xhigh, six parallel workstreams.




### Second continuation: measured offline coverage

A byte-verified snapshot of the 19 incoming files is at
`<local audit snapshot>`. Main still points at `2b57296`; changes are local and uncommitted.

- Six replacements passed the production apply path with representative
  bindings and the missing-binding rejection, and six synthetic compute PSOs
  were created on the GTX 1070. With automatic Pascal selection, four actual
  replacements passed offscreen readback. The two directional variants
  each wrote 21 fully lit misses and 21 sky pixels, leaving 982 guards intact.
  The two upsample variants each wrote 128 single-sample lit misses and left
  896 guards intact under deliberately rejected history. The other two
  replacements have different work-list/output layouts, so retain their
  binary oracle, apply contract and PSO checks without claiming dispatch.
- The thin stream's 1,172 recorded commands were regrouped and GPU conversion
  output was compared with scalar and CPU reference records. Only a source
  span wholly contained in the immutable fed heap can skip the per-record
  lookup; diagnostics and every other span retain the checks. The non-fed
  overlap regression passed. The fixture does not measure frequency or
  validate a real title scene.
- Mixed completion and reuse passed with split on and off, including a
  previous six-way wait-mode matrix. With both readback rings deliberately
  absent, the new isolated test observed three fallback fetches, delayed
  publication, the required later compute wait and release of the Shadow.
  This emulates no rings, not real OOM. A separately gated D3D12 test
  observed GPU completion before guest fence publication and then a visible
  prefix with the tail still gated. Keep production full drain. Unit-test
  binaries no longer attempt to write the NVIDIA application profile.
- Early-submit threshold A/B/B/A (debug test, 120 submissions per process)
  reached 8 splits/128 sends at 512, and 32 splits/152 sends at 256, with
  identical payloads. Median submit-through-settle for the eligible band
  was 0.86-0.90 ms at 512, versus 1.33-1.43 ms at 256. Report/off preserved
  the default number of sends. This fixture uses CPU deferred copies and
  queue signals, not title GPU payloads. Keep the static threshold and all
  overrides; no adaptive controller or production wait policy change.

- The actual pinned MeshEmu proxy passed a separate counted-DRAW test
  on 10de:1b81. With 96 vertices per group it reported [576, 576, 0, 3456]
  for scalar, partial-count, empty-count and full-count cases. The list
  method was verified to come from the staged proxy. The fixture uses
  DXIL validator 1.8 and an active raw SRV so the converter emits valid
  corner code; it stages only pinned test dependencies in a fresh scratch
  directory via scripts/tests/test-mesh-proxy.ps1. This does not measure
  live eligibility or cover the full title pipeline. Keep multi-draw opt-in.

Linked library: **642 passed, 0 failed, 45 ignored**. The above isolated
checks were run separately. Release workspace compilation and the larp
diagnostics release check passed. The title, launcher and real FPS remain
untested. No installation, packaging, commit or push.

AI assistance: Codex, GPT-6.3 Astra xhigh, six parallel workstreams.

### Repository rename and separate NoMesh renderer

The public repository is now `krambovic/vodka-oldGPUs`. GitHub reports
that it is no longer a fork. The local `origin` points at the new URL.
Keep `upstream` pointing at `CheatoOfficial/pascalvodka` for provenance.
The remote branch and tag references matched the rename snapshot. Keep
the previous preview branch and its published assets intact.

The main renderer remains MeshEmu. `scripts/select-renderer.ps1` resolves
two separate portable runtime folders before launch. The experimental
NoMesh option is core-only and uses separate shader, cache and data paths;
do not point the standard launcher's updater at it. The launcher now also
checks for the NoMesh manifest before applying a standard update.

`prepare-nomesh.ps1` pins NoMesh v0.8.5 (`2a724bba5099`) with the VODKA
replay scaffold `8c65543e1b02` and target `ad61e45734ef`. The isolated
source replay resolved the expected 71 merge conflicts and yielded tree
`42ed93a2b931f5e41ec46aef68fb39baa9b0512d`. Upstream labels it experimental.
Do not mix its executable, shaders, DLLs, or caches with MeshEmu. The 13
pinned FidelityFX source files passed SHA-256 verification before build.

34 offline selector fixtures passed under Windows PowerShell 5.1 and
PowerShell 7. A real previous MeshEmu package passed the selector dry
run without opening its launcher. The pinned NoMesh source replay was
also independently reproduced through `-Prepare`. Offline release
compilation succeeded, and the selector verified both staged runtimes.
The NoMesh manifest covers 282 files, including 206 DXILs and 69 shader
metadata files. This local core was built with ThinLTO:
`2a724bba5099-20261213224151`, SHA-256
`2969CF2CEAD10D544CDEB1A18C8FBE8B7EC7599C41D32CAFA1CAE1B246A70437`.
All seven updater unit tests passed, including the NoMesh overwrite guard.
No title or launcher was run; no FPS or in-title comparison was made.

### Next tasks in priority order

1. Test thin replay end to end using a synthetic stream with state changes,
   predicate/query boundaries, stale recordings and scalar fallback. Check
   proxy compatibility and actual eligible run frequency before enabling.
   Verify full-mode DXIL against base, create six miss PSOs, compare output
   stores and lighting fixtures. Do not assume a loaded file is bound.
2. Exercise production landing with mixed queue submissions, ticket wrap,
   compute ring exhaustion, fallback fetch and out-of-order completion.
   Compare split on/off. Retain all shared-resource waits and lifetime checks.
3. Still proposals only. Inspect fence.rs null-event waits and host.rs
   settle_for_fence. Test a targeted wait for an already queued matching
   signal with delayed unrelated work, relay handoff, device removal and
   timeout cases. Keep full drain where progress cannot be proved.
4. In host/sendprep.rs assess adaptive minimum weight only if counters
   show enough eligible calls. Preserve explicit overrides, off/report,
   dependency checks and order. Compare 512 vs 256 in bounded windows,
   including planning cost, blocked submissions and cooldown. No controller
   implemented. Recheck the full workspace before integration. Keep changes
   separate and local pending review. Never launch the title to fill gaps.

AI assistance: Codex · GPT-6 · local implementation, synthetic checks and handoff.

## Previous checkpoint (2026-12-14, local main)

Resumed from `04fd4c2` through `403db70` on local main. Follow **Where
to resume and boundaries** below. Use the exclusive helper and offline
tests. No title, launcher, installer, packaging, push or publication.
Gemini remains at `dcaa8f9`. HLSL, bindings, Balanced settings, frame
generation defaults and the old portable are unchanged.

- `43d6bda` keeps the flight count accurate during concurrent landing and
  skips range index publication for submissions without tracked ranges.
  The lander swaps empty batch storage back into the queue.
- `7aafa13` skips unsuitable free trees while preserving the original heap
  and first-fit offset. Tests compare 256 fragmented layouts with exhaustive
  search, including the two-piece upload reserve. Aligned buffer size
  overflow declines placement.
- `cc782cb` uses private auto-reset events for CPU texture residency waits.
  If a relay or paging event cannot be registered, the fallback polls
  outside the queue lock with a single deadline in watchdog mode. Off,
  report and an explicitly disabled bound keep their existing timeout policy.
- `403db70` uses bounded owner-range insertion for up to four changes
  in an index of at least 16 entries. Full-sort parity passed across 2,100
  updates. See [measurements and limitations](ISSUES.md#gtx-1070-queue-and-buffer-heap-checks).

Offline linked larp-gpu library run **632 passed, 0 failed, 30 ignored**.
Of those ignored, 16 D3D12 checks passed independently on GTX 1070,
covering the previous 15 plus simultaneous delayed graphics and compute
queues. Repeated the delayed queue and texture residency checks in all
three wait modes. Timeout and removal were simulated. No actual driver
fault or forced Windows event-registration failure was induced.
The linked test executable SHA-256 is
`3B71B60F4DBC779966FBA903F637990805368786504AD6FE01C71E9CF6CAF9D8`.
The known LNK4098 warning remains. Release check with diagnostics and
git diff --check passed. No in-title stability or FPS data.

Next, measure actual line lock hold times and contention with concurrent
recorders, then check whether bulk all-writer batches merit a different
merge. Keep the existing sort fallback until measurements support it.
Recheck Gemini status before any shader integration.

AI assistance: Codex · GPT-6 · implementation, offline checks and measurements

## Previous checkpoint (2026-12-14, local main)

Resumed from `8515120` through `1731032`. Preserve the workstation and
ownership rules in **Where to resume and boundaries** below. Use local
`main` and the exclusive build helper. No push, packaging, launch, installer
or installation changes. Gemini still owns HLSL at `dcaa8f9`. Balanced
defaults and frame generation settings are unchanged. The earlier portable
does not contain these commits.

- `48a7f22` stops the relay scan at the first incomplete flight. The worker
  reuses its landing and write buffers and rebuilds the global range union
  from per-owner ranges. All 12 focused scheduling tests passed.
- `0cd43e2` packs mapped rows directly into the final shared image and
  checks footprint arithmetic before copying. CPU benchmark and fixture
  details are in [ISSUES.md](ISSUES.md#gtx-1070-texture-readback).
- `2b2726f` verifies completion on three readback paths before consuming
  bytes and releases the private mip list lock before packing. Injected
  signal, event registration, short completion and removal cases passed.
  The injection was in the control flow test. No real device fault was induced.
- `1731032` rejects device removal during texture paging and stores the
  two common queue keys and small retirement batches inline. The GTX 1070
  enqueued 21 textures in batches of 12, 8 and 1 while reusing 12 fences.

Offline linked larp-gpu library run **627 passed, 0 failed, 29 ignored**.
Ran 15 of those ignored D3D12 tests separately, all passed. Coverage
includes ambient lighting, both MeshEmu fixtures, stride tables, indirect
clamping, copyback, retained descriptors, detiling without the debug layer,
delayed input reuse, sparse unmap, cross-queue waits, MVFG history,
conversion ring lifetime, paging and mip readback. The latter also passed
with `LARP_CARD_WAIT=off`, `report` and `watchdog` in separate processes.
Linked test SHA-256
`D545B9F31CB782155401EDA4E700CC888CF51E9C930C4BA2B03C91D83FA26BF6`.
Offline release check with diagnostics and git diff --check passed.
The linked test build still reports LNK4098. No title-level timings.

Next, profile relay lock time on mixed queue traffic, including long
backlogs and multiple shadow owners. Check residency contention and
wait registration failures under a synthetic backlog before changing
timeouts. Recheck Gemini's branch before any new shader integration.
Do not treat CPU packing times as frame times.

AI assistance: Codex · GPT-6 · implementation, offline tests and benchmarks

## Previous checkpoint (2026-12-13, local main)

Resumed from `8909e54`. Keep the boundaries and build instructions below.
The previous pause and the first two next-work items are superseded.
All commits remain local. No title, launcher, installer, packaging or push.

- `5bb4a35` limits recoverable mip readback failures to recording before
  submission or mapping after completion. A failed fence signal or event
  registration after submission now takes the fatal GPU path before the
  destination can be dropped or the allocator reused.
- `83b97a4` captures the Windows error on WAIT_FAILED for both watchdog
  and fallback waits. The two queue timing threads have separate waits.
- `e0d6ee2` checks Texture2D UAV mip and plane at words 2 and 3. The new
  regression failed on the old predicate with nonzero inactive words and
  now passes. Gemini remains at `dcaa8f9`. HLSL and bindings are unchanged.
- Offline single-threaded larp-gpu library run **621 passed, 0 failed,
  27 ignored**. Release check with diagnostics and git diff --check passed.
  No driver fault was injected. No new GPU timings or in-title validation.
  The earlier portable and synthetic results belong to earlier revisions.

Next, cover post-submit failures with an isolated fault-injection test.
Recheck Gemini status before shader integration and retain the output and
timing requirements from items 3 and 4 below.

AI assistance: Codex · GPT-6 · implementation and offline checks

## Previous checkpoint (2026-12-13, 20:34 UTC)

**Work is paused at the maintainer's request.** All six Codex subagents have
finished or been stopped; no further Codex work or recurring checks were started.
Resume only on the maintainer's next instruction. This section supersedes older
build pointers below; keep those sections as history.

### Where to resume and boundaries

- On the attached Windows workstation, use
  `<local source checkout>`, branch `main`.
  Run `git status -sb`, `git log -10 --oneline`, `git remote -v`, and
  `git worktree list` before editing. The checkpoint containing this section
  follows `3a482c4`; use Git for the current HEAD. Nothing from this round was
  pushed or published. The verified fork remote is
  `https://github.com/krambovic/pascalvodka.git`; do not push or publish unless
  the maintainer explicitly authorizes it. Do not modify upstream.
- Read `AGENTS.md`, `COORDINATION.md`, this section, and `ISSUES.md`.
  Read `D:\Pascal1070-build\parallel\status\codex.md` and `gemini.md`
  for current ownership and ready SHAs; check those notes against Git.
  Codex integrates on `main`; Gemini owns HLSL in the separate `gemini/shaders`
  worktree. Do not edit that checkout or its status file. Coordinate shared
  interfaces first; do not revert concurrent changes. Use English for project
  files and commits; report to the maintainer in Russian.
- Do not launch the title, launcher, installer, or launch scripts. Use offline
  tests and isolated synthetic D3D12 checks only. Keep Balanced defaults and
  frame generation off by default. Keep the existing installation, saves,
  imported files, personal settings, old builds, and caches untouched.
  On the 16 GiB workstation, source `D:\Pascal1070-build\parallel\env.ps1`
  in every build shell, use `Invoke-VodkaExclusive { ... }` for heavy builds
  and GPU tests, keep one Cargo job and separate target caches, and never
  remove the lock or run multiple GPU benchmarks at once.

### What changed in this checkpoint

- **Lighting:** exact ambient source and fixture from Gemini `dcaa8f9` are
  integrated together (range `bf31ceb..dcaa8f9`). Reflection caches point
  depths, retains `InterlockedMax` and both group barriers, and adds
  `knee=0.7` coverage. Do not integrate `b2f44d8` alone: it removes the
  atomic write. The untuned shader path stays as the reference.
- **View compatibility:** Resolve rejects the already selected incompatible
  mip/plane before the full-resource dispatch; it does not guess another
  texture. Reflection keeps its separate smaller-mip behavior. RT-miss
  selection now recognizes explicit PSV0 ray-tracing structure bindings
  even without `.views`, while retaining existing malformed-file validation.
- **Stability:** when the GPU watchdog is disabled, a failed Windows event
  wait is not treated as GPU completion. A partial PSO cache record no longer
  consumes the next key; the append preserves existing bytes.
- **CPU and memory:** the held-queue traversal uses inline storage for up to
  eight entries and reuses overflow capacity per drain call. MeshEmu's CPU
  lookup record shrank from 16 to 12 bytes; its GPU layout and fallbacks are
  unchanged. These are structural optimizations, not measured FPS gains.
- **Preflight:** `scripts/check-install.ps1 -PortableOnly` checks the stock
  archive without optional FSR or imported game state. Default mode still
  checks FSR readiness. The installer now stops if preflight fails, before
  precompilation or launch. The installer itself was not run.

### Verification and artifacts

- This checkpoint's library run: **620 passed, 0 failed, 27 ignored**.
  The separately run D3D12 fixtures for lighting, MeshEmu list reset, and
  four-source MeshEmu across four batch densities all passed. Linked test
  binary SHA-256:
  `88affdba75f9a901c3503540b5add65887ac84c48db4131f150b6fa9758b3fab`.
  The offline release check with `diagnostics` passed. The portable checker
  passed eight synthetic cases in both PowerShell 7 and Windows PowerShell.
  Installer failure propagation was checked with four isolated control-flow
  cases, not by running the installer.
- Typical repeat commands: `cargo test --offline --locked -p larp-gpu --lib -- --test-threads=1`
  and `cargo check --release --offline --locked -p larp --features diagnostics`.
  Run under the shared lock. For isolated GPU fixtures, link the test binary
  with SDK 620 using the authorized local `D:\Pascal1070-build\agility.obj`
  and matching `D3D12\D3D12Core.dll`, set `LARP_DEFER_LISTS=0`, and run each
  named ignored test with `--ignored --exact --nocapture --test-threads=1`:
  `ambient::tests::ambient_points_match_the_standard_shader`,
  `draw::corner_batch_uses_fresh_records_after_list_reset`, and
  `draw::corner_test::corner_indirect_consumes_four_sources`
  (set `LARP_CARD_TIMES=1` and `LARP_TEST_MESH_SWEEP=1` for the density sweep).
  The script fixture is `scripts/tests/test_check_install.ps1`.
- **The existing portable build is older than this checkpoint.** Snapshot
  `de53ea2`, build ID `de53ea2450c2-20261213191752`.
  ZIP: `D:\Pascal1070-build\source-de53ea2\dist\vodka-win64.zip`.
  SHA-256: `99528d1fcf83d966579aae74c384d0ffe5a5dbd9bc601dba536dc8f9819aa62c`.
  The ZIP carries 168 shader files, not FSR. The separate local folder
  `D:\Pascal1070-build\vodka-1070-de53ea2-ready` includes the previously
  installed FSR files and passed file preflight. It has not been launched.
  Do not overwrite either artifact. The build-path fix `3a482c4` prevents
  shared Cargo cache reuse from pinning the previous source directory's
  shader outputs; it was checked with a two-root fixture. A later portable
  should use a fresh isolated clone, pinned local dependencies, offline
  Cargo, and `-LowMemory -SkipInstaller`, with both Build IDs and the ZIP
  digest independently checked. No new portable was made this round.

### Next work, only after the maintainer resumes

1. Correct `neutral_uav` in `ambient.rs`: its explicit Texture2D UAV
   predicate still reads inactive union words `[4]/[5]`. The real mip/plane
   are `[2]/[3]`. Resolve's new guard prevents a false acceptance, but
   nonzero inactive words can still cause a conservative false rejection.
   Coordinate with Gemini; add a focused test with nonzero inactive words,
   base/nonbase mip, plane, and format. No patch for this was made.
2. Keep GPU wait and lifetime correctness ahead of small wins. In the
   current wait fallback, `WAIT_FAILED` is handled safely but logs only the
   wait status. Capture the underlying Windows error immediately if improving
   diagnostics. The separate readback-after-submit failure/lifetime path
   still needs review. No actual driver problem was reproduced here.
3. Recheck Gemini's branch and status before any later integration. At
   handoff, `dcaa8f9` was the last reviewed shader SHA. Prototype GATHER and
   SFU variants are not ready; reject quality changes without independent
   GPU timing and output comparisons. Do not promote the test-only PSO
   discovery cache without optimized data for both repeated and unique
   streams. Historical synthetic timings do not establish frame-rate gains.
4. User-level FPS, game compatibility, and long-session stability remain
   unverified. Do not infer them from an individual pass or launch anything
   without new instructions from the maintainer.

## Resume here

Read [COORDINATION.md](COORDINATION.md) for ownership and the shared local status notes.
Codex integrates on `main`. Gemini uses the separate `gemini/shaders` worktree.
In both checkouts use the parallel environment helper before a build or GPU test.

Codex continues on `main` tracking the maintainer's `origin/main`. The fork integrated the 26
existing commits through `f984982` by fast-forward, preserving their hashes. The local
build uses [`ef854f1`](https://github.com/krambovic/pascalvodka/tree/ef854f10986ceb3b39998a9f21b59267f52f9dc6).
The old preview branch can still appear as the default in GitHub.

Check the checkout before editing. The isolated packaging clone points to the local workspace.
Use the verified fork remote for pushes.

The build is an experimental 0.8.2 candidate. Use `da3724b` for direct comparison. Preview 1 (`9711703`) remains available.
No in-game run was requested or performed. Do not start the title. No overall FPS, visual quality
or long-session stability gain has been established.

## GTX 1070 indirect lighting

The runtime compiles the indirect lighting HLSL in `crates/larp-gpu/src/ambient.rs`.
The desktop GTX 1070 on native Windows uses 32 by 6 threads and 576 cells per tile.
Each of 75 groups covers 192 points and reads the 2,304 cells in four tiles in the
original order. Other devices use the previous dispatch. Set `LARP_AMBIENT_1070=0`
before process startup to compare the standard kernels. This switch does not invalidate
the title pipeline manifest. A failed tuned PSO creation falls back to the standard shader.
Run `ambient_points_match_the_standard_shader` separately on D3D12. ISSUES.md records
the benchmark. No full-frame measurement is available.

The gather commit is `e444f96`. The follow-up mean pass uses one group of 256 lanes
to stage the 2,304 RGB cells in 27 KiB of shared memory. Only lane zero sums them in the
original order, preserving the temporal average. The same runtime switch controls all five
optimizations. The startup line `ambient lighting passes` shows the selected group, tile,
`staged_keep`, `staged_mean`, `tiled_raise` and `tiled_reflect`. Tile flags report availability. The resolve still
uses direct reads below 768x432 on either axis and for constant lighting.

The mean commit is `89cd404`. The resolve shares a 4 by 4 region across 64 pixels.
The shader must synchronize before any out-of-bounds lanes return. Preserve the dither
bounds when changing group size or point resolution. The ignored readback now covers
eleven synthetic inputs with fresh and existing history. It compares all cells, point
coefficients, diffuse pixels and reflection texels.

On a GTX 1070, reflection groups vote on sky coverage before staging 25 RGB coefficient
sets. Individual taps can fall back to direct reads on small UAV mips. The shader keeps
the full sky blend. At 556x312 the mostly-geometry case went from 67.552 to 54.912
microseconds per pass. The all-sky case was effectively unchanged. Only 10 of 74 old
log intervals reported reflection work. Radiance capture distributes the 25 samples
per cell among five lanes. At 1112x624 it went from 26.624 to 15.360 microseconds.
See ISSUES.md for settings, timing spread and coverage.

On synthetic 1112x624 inputs the combined mean, placement, gather and resolve sequence took
801.120 microseconds versus 973.184 before these changes. The neutral replacement can skip
resolve. The historical log contains resolve entries, but actual frequency and overlap with
other GPU work remain unknown. Do not extrapolate a frame rate from these timings.

## Local candidate and rollback

Use `Desktop/vodka-1070-ef854f1/vodka-launcher.exe`. Its portable config selects the matching
executable and `D:\Pascal1070-Data-ef854f1`. All 15 data files matched `da3724b` at copy time.
The copies can diverge after use. The previous installations remain intact. The shader and
MeshEmu caches on D: are shared. Only the executable path and data path changed in the config.
Balanced is still 1080p with FSR, sharpening 0.4, a 30 FPS cap and frame generation off.
GPU timing log is off by default.

The isolated source and ZIP are under `D:\Pascal1070-build\source-ef854f1` and its `dist` folder.
The original workspace's `dist` still contains Preview 1. Both executables carry build ID
`ef854f10986c-20261213174638`. The low-memory build ran from a clean clone with no installer.
The new HLSL is embedded in the executable. The external replacement sources and build logic
were unchanged. All 169 replacement files match the verified `da3724b` ZIP. Only the two
executables, README and changelog differ between the candidate ZIPs.

All 214 extracted entries matched the new archive. The packaged shadow selection test passed.
Local FSR and SDL runtimes were copied separately, then the installation check passed.
The clean ZIP excludes private settings, data, caches and those optional runtimes.

| Artifact | SHA-256 |
|---|---|
| vodka.exe | `305f2f2ca278c2179a7bf76821b9f61079c13cdbd5d94242db73eb76dfe044a1` |
| vodka-launcher.exe | `d673c3cd4f6d1c9893b38f41d3dc92a6659f3c8fdc0d46e83852e3644e575483` |
| Candidate ZIP (`ef854f1`) | `5f4d5e6ff12bc1c77f90d6dde08d3bd5a7c4d73d43087e546e45c18fd0150733` |
| Previous ZIP (`da3724b`) | `cbeabf1a68ce3876a479b1f3ff03be6131096864e0f9f236e5cf6d66831ed7d2` |
| Preview 1 ZIP | `2662bb3717bcd208f31563b57ffc6cf224c771ae08b3b33bf1c1da78bb748a17` |

## Changes since Preview 1

| Commits | Scope |
|---|---|
| `d763fdd`, `aa70c10` | Fixed recent MeshEmu source slots and borrowed the corner draw signature and scratch resource. |
| `f865732`, `7d5370c` | Cached stage access flags and startup shader exclusions. Live exclusions remain dynamic. |
| `bbef3bd`, `866f1d9` | Checked recording IDs before writing to the batch and reused GPU addresses from buffer shadows. |
| `c667d01`, `868d543` | Retained both generations of motion and depth inputs through the GPU fence. Combined the first clear with preparation and reused descriptor and pyramid bindings. |
| `ae78cbe`, `7a8a3ba` | Added an independent texture readback check and recorded coverage in ISSUES.md and CHANGELOG.md. |
| `c15eab9`, `7930546` | Reduced upload table size and scoped the MeshEmu barrier to the scratch buffer. |
| `7a9d33d`, `4f0e92b` | Added optional mesh profiling and fixed the diagnostics dependency. |
| `1374cfc` | Tested frame generation pool saturation with a delayed queue. Test-only follow-up. |
| `e444f96`, `89cd404`, `da3724b` | Shared light samples in the gather, mean and resolve kernels on desktop GTX 1070. |
| `3147d40`, `eee015e` | Shared half-resolution reflection samples and parallelized screen radiance capture. |
| `fe646d4`, `ef854f1` | Sharded the mesh and shadow counters and removed nested descriptor searches. |

## MeshEmu changes in the current package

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
Run this ignored test alone with `--nocapture`. Both versions passed. Set `LARP_CARD_TIMES=1` for the conversion zone check. The measured difference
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
Release checks with and without diagnostics and the workspace suite passed at `ef854f1`. The GPU crate
reported 604 passed and 25 ignored. Separate reruns covered the full lighting readback,
both MeshEmu tests, delayed input pool and both MVFG modes. All four CSV tests passed. The unchanged launcher previously passed all 44 tests. The workspace summary includes a nested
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
For the lighting fixture, use the test binary built with those exports and run
`--ignored ambient_points_match_the_standard_shader --test-threads=1`. Standard and
tuned PSOs are created explicitly. The automatic PCI ID gate is outside this fixture.
The local timestamp harnesses and extracted shader text stay under
`D:\Pascal1070-build\ambient-9f14cff`. The six workloads use alternating dispatch order.
The new capture, reflection, combined timing and CPU comparison harnesses are in
`D:\Pascal1070-build\reflect-f984982`. Keep synthetic test inputs separate from the title.
Check the packaged shader selector with `LARP_SHADER_REPLACE` pointing to the extracted
`shader-replace` directory and the ignored test `packaged_shadow_variant_for_blackwell_616_92`.

## Next work

Prioritize the base render path with frame generation off. Investigate the missing depth
cases in the historical reflection counters using synthetic descriptor tables. Avoid guessing
a texture when the expected view is missing. Measure indirect conversion batch occupancy
and pipeline waits before changing image quality. Check live shader exclusions while recording.
Keep the existing Balanced profile until there is comparable evidence. The next in-game
validation requires the maintainer to change the current no-launch instruction. Use the same
route, settings, driver and cache state on both builds. See README.md for the comparison protocol.

AI assistance: Codex · GPT-6 · implementation, offline testing, packaging and handoff
