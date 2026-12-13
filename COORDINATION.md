# Parallel development on the GTX 1070 fork

Codex integrates on `main`. Gemini works in a linked Git worktree on `gemini/shaders`.
The two directories have independent files, indexes and HEADs. Branches, objects, tags,
remotes and the stash are shared. Do not reset, clean, stash, switch, rebase, force-push
or run maintenance on the other checkout. Never launch the title or launcher.

## Ownership

| Owner | Scope |
|---|---|
| Codex | Main render path, CPU, memory, MeshEmu, indirect execution, descriptor lookup, D3D12 scheduling, integration, shared docs and packaging |
| Gemini | Ambient and reflection HLSL in `crates/larp-gpu/src/ambient.rs`, matching tests in `crates/larp-gpu/src/ambient/tests.rs`, source replacements in `shaders/replace/` and shader-specific test fixtures |
| Coordinate first | Shader translation in `crates/larp-shader/`, binding layout, root signatures, shared constants, host changes outside the owned files, build files, dependencies and other shared interfaces |

Start with [HANDOFF.md](HANDOFF.md) and [ISSUES.md](ISSUES.md). Check the branch, status,
base commit and remote URL before editing. Use English in Git and Russian with the maintainer.
Keep the existing Balanced quality settings. Leave private inputs, binaries, caches, logs
and local harnesses outside Git. Only Codex updates this document and the shared project notes.

## Local handoff

On this workstation the shared directory is `D:\Pascal1070-build\parallel`. It is outside
the worktrees. Read `status/codex.md` and `status/gemini.md` at the beginning of a task,
before touching shared interfaces and before handing off. Each agent writes only its own file.
Record the current base, claimed paths, state, commit IDs, tests, before/after numbers,
fallbacks, known regressions and any request for the other agent. For shared interfaces
wait for an explicit acknowledgement in the other file. Continue independent work meanwhile.
The two apps do not exchange chat messages or wake one another automatically.

In each new PowerShell process, start in the correct worktree and run

```powershell
. 'D:\Pascal1070-build\parallel\env.ps1'
git status -sb
git worktree list
Get-Content "$env:VODKA_PARALLEL\status\*.md"
```

The helper checks the checkout and branch. It sets the local DXC, a separate Cargo target
and test cache per worker, and one Cargo job. Use the helper for all heavy builds, GPU
tests and timings. Both workers share a 16 GiB host and one GTX 1070.

```powershell
Invoke-VodkaExclusive { cargo test --offline --locked -p larp-gpu --lib ambient:: -- --test-threads=1 }
```

Run work synchronously inside the block. A busy worker waits up to 20 minutes. The OS
releases the exclusive file handle on completion or process exit. An empty lock file is
normal. The lock is cooperative and does not affect programs launched outside the helper.
Do not nest the helper or delete the lock file. Codex uses the same wrapper for packaging
and changes `CARGO_TARGET_DIR` to the existing release directory in that process only.

Gemini can also run `Invoke-VodkaAmbientTest` directly. It takes the same lock, links
the local Agility SDK exports and runs the single synthetic lighting readback. Historical
benchmark sources are copied into `$env:VODKA_BENCH`. Review them before use. Work on
private copies and verify shader macros, dispatch dimensions and reference revision.

## Review and integration

1. Gemini commits each tested change on `gemini/shaders` and pushes with
   `git push origin gemini/shaders`. Verify the destination
   `https://github.com/krambovic/vodka-oldGPUs.git`. Mark the exact tested SHA ready
   in the shared Gemini note. No direct pushes to main, releases or auto-merges.
2. Codex reads the note, inspects `git log main..gemini/shaders` and
   `git diff main...gemini/shaders`, then reviews the exact proposed SHA, provenance,
   shader outputs and any build script changes. Integrate only the reviewed commit range.
3. Codex runs the relevant tests and release checks, pushes verified changes to
   `origin/main` and records the integration SHA in the Codex note. In-title validation
   remains pending. Gemini synchronizes from local main with `git merge --ff-only main`
   only when the shader worktree is clean and its tip has been integrated. If histories
   diverge, coordinate with Codex before updating the branch.
