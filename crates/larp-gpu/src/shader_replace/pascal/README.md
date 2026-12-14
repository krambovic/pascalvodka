# Offline wind-volume fixture (GTX 1070)

This folder is test input, **not** a production replacement. Do not copy it
to `shaders/replace`, `shader-replace` or the install directory. No default
changes, downloaded shader binaries, game files or captures are involved.

## Provenance

- Moriz Brasco, [MorizBrasco/amer, acf60cec617f133ec38cd82e9786c14859673993](https://github.com/MorizBrasco/amer/blob/acf60cec617f133ec38cd82e9786c14859673993/shaders/replace/cc7b23cc0b6a8eba.compute.hlsl),
  `shaders/replace/cc7b23cc0b6a8eba.compute.hlsl`, GPL-3.0-or-later
  (upstream workspace license; see the repository LICENSE). Unmodified
  HLSL, Git blob `1c96fd4cfca5164ffb33aaf7c9c20bd0f2d1c997`, SHA-256
  `72e5bb4298659eb7d3100c78300aaca5bff3c383e53caaf76115cb414634ba53`
  with LF endings. Retain the author, repository and revision in any commit.
- Uses the existing `shaders/replace/view_heap_layout.hlsli` from
  vodka-oldGPUs `390c107f1b3f0ac6638aebeb5723e9fbaf8dcbe0`, identical to
  the upstream include (SHA-256 with LF endings:
  `c8ce2a708043a71674e141b669468fc117f5e6a9119922fcd3a390a394d10b3f`).
- The host harness and closed-form oracle are independent of AMER's
  runtime. AI assistance: Codex, GPT-6.3 Astra, synthetic test design and code.

## Run

In an offline Windows developer shell with a trusted **absolute** `DXC`
path and the same Agility SDK test link setup as the other Pascal readbacks,
use the existing exclusive worker lock. On the shared workstation:

```powershell
. 'D:\Pascal1070-build\parallel\env.ps1'
Invoke-VodkaExclusive {
    cargo test --offline --locked -p larp-gpu --lib shader_replace::pascal::amer_wind:: -- --include-ignored --test-threads=1 --nocapture
}
```

Without `--include-ignored`, only the layout-negative and CPU oracle tests
run. To isolate DXC/PSV without a device, filter on
`shader_replace::pascal::amer_wind::compiled_contract` with `--ignored --exact`.
The GPU test is `shader_replace::pascal::amer_wind::wind_readback`.

Each ignored test compiles only the two embedded sources in a new scratch
directory with `-nologo -T cs_6_6 -E main -HV 2021 -O3 -Qstrip_reflect`.
It rejects invalid digests, embedded root signatures, a different shader
model, PSV stage, workgroup or register set, and checks b0's 32 bytes
against the DXC listing (PSV does **not** contain its size). It prints the
outer DXBC digest, not the inner shader hash. Compiler versions may
produce different valid digests. Nothing is loaded from a replacement
directory. No precompiled shader is accepted as input.

## What this checks

This uses the existing synthetic compute root (spare static s0, unused),
eight b0 dwords, a t252 raw SRV table, t253 raw root SRV in space 1,
and a directly indexed resource heap. Dwords 4 and 5 are synthetic table
bases 0 and 4096; dword 6 is the volume count. The t252 list starts at
byte 0 or 512. The host writes the list's byte offset times eight
(`draw.rs::table_lists`), so the shader's `(base + byte_offset) >> 5`
looks up dwords 0 and 128/129/130. They name raw time constants (unused
on this path), grid, volume and the RGBA32F 3D UAV respectively. The
hemisphere case adds raw-view biases of 4 and 12 **bytes** via t253.

Each dispatch is one 4×4×4 group into an 8×8×8 texture, reset to
`(0, 0.25, -0.25, 0)`. Voxel centers are at half-integers. An identity
transform and AABB from (0,0,0) to (4,1,1) admit only x=0..3 at y=z=0.
One type-4 radial field is centered at (2,0.5,0.5), with magnitude 4,
no attenuation and a speed cap of 1. This gives an exact independent
oracle: x clamps to -1 left of center, +1 right of center, y/z stay
unchanged and w becomes 1. Every channel of every actual texel is
compared bitwise; row padding is not read.

| Input | Changed | Unchanged |
| --- | ---: | ---: |
| Count 0 | 0 | 512 |
| Count 1, full sphere | 4 | 508 |
| Count 1, +X hemisphere | 2 | 510 |

## Before any real use

This is **not** a match against the original translated shader. A
nonempty b0 passes the ordinary `shader_replace::declared` test; it says
nothing about where the two tables and count come from. At this baseline
`larp-shader/src/emit/lower.rs::user` uses native user-data index + dword
minus 16 for a spilled layout (zero otherwise). Host-only values follow
the native layout. Group-base insertion depends on native GroupID uses,
not the replacement's numthreads. The negative tests reject an aliased
table, a missing count, a group-base substituted for count and missing
shifts, even where b0 still rounds up to eight words.

Before considering selection, obtain the real translated HostShader and
root data for this hash. Verify the indexing and meaning of b0[4..6],
view types and offsets, shifts and heap variant, dispatch dimensions,
resource states and output format. Compare against original output for
nontrivial volumes, overlaps, clipping and node/segment paths (types
0–3 and 5), plus nonzero t0 scale and in-heap constants. This fixture
establishes none of that, nor visual fidelity, stability or performance.
