# Credits

PascalVODKA is an unofficial fork of VODKA with the GTX 10 (Pascal) support of pascal-gtx10 ported onto it. It exists because three projects publish their source under GPL-3.0. This file records the chain.

## This fork

- **PascalVODKA** — maintained by CheatoOfficial and contributors: [CheatoOfficial/pascalvodka](https://github.com/CheatoOfficial/pascalvodka).
  - Ported the GTX 10 pack onto VODKA.
  - Ported MVFG (multi-frame generation on any card, by Omnicrash; see [below](#where-mvfg-comes-from)) and `LARP_FG_TURN_RESET` (camera-turn reset).
  - Added the Windows system D3D12 runtime selector (`LARP_AGILITY=0`), the `exposure` setting, optional full pipeline retention at startup, the MVFG HUD-less capture, `LARP_HITCH_MS` hitch logging, and `LARP_RESERVE_F5` for the Kerosene trainer.

## Base fork

- **VODKA** — by skuza and contributors (GPL-3.0-or-later): [skuza-oss/vodka](https://github.com/skuza-oss/vodka).
  - The high-performance Windows x64 fork of larp that this repository builds on: its CPU-side speed work, launcher, D3D12 submission path, shader replacements, ultrawide support, controls and PC setup.
  - VODKA's own credit list is reproduced in the [README](README.md#license-and-credits) and remains in force.

## GTX 10 pack (source of the Pascal port)

- **pascal-gtx10** — by cicicitroen and contributors (GPL-3.0): [cicicitroen/pascal-gtx10](https://github.com/cicicitroen/pascal-gtx10).
  - Mesh-shader emulation integration (meshemu corner batches, skip lists, async conversion).
  - The indirect-light stand-in and its live tuning file (`ambient-live.txt`).
  - Clean ray misses (`LARP_RT_MISS`), barycentric/16-bit lowering, and the TEX LAYOUT hang skip.
  - The phone-screen-by-day fix, the far-cascade shadow skip (`GTX10_OMBRES`), the `LARP_LEAVE_OUT` skip list, and the pack launcher.

### Where the GTX 10 code comes from

pascal-gtx10 names the projects its changes came from or were adapted from, and the ported code cites their commits. They are credited here as their licenses require:

- **larp** — the Xbox Series compatibility layer; GPL-3.0. [larpcity/larp](https://github.com/larpcity/larp).
- **FF7:Rebirth Mesh-Shaderless patch** ("meshemu") — first written by **JamieTheAnything**; GPL-3.0. The `d3d12.dll` proxy and shader converter that emulate mesh shaders, which `meshemu.rs` drives. Its handling of draws that overflow its working buffer follows **lonewolf0622**'s [DirectMesh](https://github.com/lonewolf0622/Mesh-Shaders-for-Rdna-1-). [JimmyMcThiccus/FF7-Rebirth-Mesh-Shaderless-patch](https://github.com/JimmyMcThiccus/FF7-Rebirth-Mesh-Shaderless-patch).
- **AMRIATO** — by **3amriiato**; GPL-3.0. The corner draws for indirect mesh dispatches, the hardware-adapter choice for two-card systems, the NaN scrub and the preset of left-out mesh programs (`LARP_LEAVE_OUT`). [3amriiato/AMRIATO](https://github.com/3amriiato/AMRIATO).
- **VIctory-NVIDIA** — by **trustno1-coder**; GPL-3.0-or-later. The NaN scrub's origin (`77e13a9`), by way of AMRIATO. The repository is no longer online.
- **VIctory-Hydra** — by **ToLIMan**; GPL-3.0. The indirect-light stand-in (`ambient.rs`) and its hook after the title's dispatches (`60d36c72`). [ToLIManl/VIctory-Hydra](https://github.com/ToLIManl/VIctory-Hydra).
- **VIctory-Belobug-AMD** — by **beloooo**; GPL-3.0-or-later. Where a stand-in for the traced indirect light can go, and its shading in creases (`06031237`, `4f45ab88`, `cd9f78ce`). The original repository is gone; a mirror is at [Dxhiio/VIctory-Belobug-AMD](https://github.com/Dxhiio/VIctory-Belobug-AMD).
- **VIctory-7900XTX** — by **avatarmanz**; GPL-3.0-or-later. The stand-in's light band (`77137b9`, `126acb3`). The repository is no longer online.
- **darner-nomesh-patch** (now larp-nomesh-patch) — by **cgz12345**. The far-cascade shadow skip (`GTX10_OMBRES`) and the barycentric fallback method. [cgz12345/larp-nomesh-patch](https://github.com/cgz12345/larp-nomesh-patch).

### Where MVFG comes from

- **MVFG** — written by **Omnicrash** for larpcity/larp ([#98](https://github.com/larpcity/larp/pull/98), `8f9b63f`), ported from the PS5 frame generator of the same title.
- **ps5-mvfg** — by **Swordpdf** and contributors; GPL-3.0. That PS5 frame generator, where MVFG's rules and their numbers were tuned. [Swordpdf/ps5-mvfg](https://github.com/Swordpdf/ps5-mvfg).
- **`LARP_FG_TURN_RESET`** — first written for pascal-gtx10 in [cicicitroen/pascal-gtx10#27](https://github.com/cicicitroen/pascal-gtx10/pull/27).

## Other upstream projects credited by VODKA

These projects are credited in VODKA's own credit list; their code, fixes or reference behavior are part of the base this fork inherits. See the [README](README.md#license-and-credits) for what each contributed.

- **VIctory**, by Marvisak and contributors — the original Xbox Series compatibility layer.
- **XCL**, by ivall and contributors — reference for title behavior.
- **Darner**, by TrustNo1 and contributors — mouse and keyboard bindings, 1:1 mouse look, hooks and screen-effect strips.
- **larp (CNF build)** and its contributors — the direct source base of VODKA.
- **Community Enhanced larp** (`gamingwithhomie/larp`) and contributors — ported correctness, stability and performance fixes.
- **VI-Ultrawide**, by outcome — ultrawide and any-resolution support.
- **Universal MFG-Unlocker**, by dashdogy — native DLSS Frame Generation unlock on RTX 20/30/40.
- **OceanDrive**, by SpaYco and contributors — async PSO compilation and shader-heap setup.
- **Upstream `larpcity/larp`** contributors — the CPU/GPU/DXR/shader improvements integrated into VODKA.
  - FSR stack-based dispatch bookkeeping from Altroo, [larpcity/larp#3756](https://github.com/larpcity/larp/pull/3756), commit 14bcf808d3e81e4eb0da2dfe0dd5f7355bad2424 (GPL-3.0-or-later).
- **GIMZZY** — audio crackling fixes, RAM/VRAM leak cures and GPU overlap improvements.
- **DropItLikeItsHot** (`RicerBoy/DropItLikeItsHot`), **MiniXS** (`Androtim/MiniXS`) and **Boxon** (`CaullenOmdahl/Boxon`) — descriptor, watch and worker fixes.

Third-party runtime components keep their own licenses: FSR 3.1 (AMD), DLSS/Streamline (NVIDIA), SDL3 (zlib), and the DirectX Shader Compiler (LLVM/Microsoft).

## AURA comparisons and adaptations

- [nogueiraaaabb/aura v1.0.3](https://github.com/nogueiraaaabb/aura/tree/e0a28e2402cac47ba6907fdcc3ccfb3b68fc4e55),
  GPL-3.0-or-later: MarceloPNogueira, nogueira and the contributors credited
  in the original history. Reviewed as a source reference for WDDM residency
  hints, pipeline manifests (LarpCity #3899), optional pacing and object LOD,
  XeSS live controls, soft RT switch handling, and crash context.
- No AURA release binaries, shaders, saves, admin scripts or settings were copied.
  Source commit messages identify the individual changes and upstream lineage.

## Game files

No game files, game code, game assets, saves, caches or proprietary SDK binaries are shipped in this repository. Supply your own copy of the title. Everything here is the compatibility layer's own source and replacement shaders.
