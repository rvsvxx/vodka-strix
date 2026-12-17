---
name: vodka-strix-workflow
description: >-
  Optimization invariants, debugging workflow, and release packaging runbook for
  vodka-strix (AMD RDNA 3.5 / Strix Halo / UMA). Use when tuning Series S/X FPS,
  editing larp-gpu/larp-shader, updating launchers/presets, or cutting a new release.
---

# vodka-strix Workflow & RDNA 3.5 Invariants

## 1. Fast Iteration Rule
- Only rebuild `vodka.exe` (`cargo build --profile z13 -p larp`) when `.rs` source files change.
- Launcher `.ps1` scripts and `presets/settings-*.ini` take effect immediately with zero rebuild.

## 2. Proven RDNA 3.5 / Strix Halo (`0x1586`) Invariants
- **Keep `F10` Upscaler Menu Unlocked**: Never set `LARP_UPSCALER` or `LARP_UPSCALER_SCALE` in scripts, and never hardcode an FSR version pin in `crates/larp-gpu/src/fsr.rs`. Use `LARP_FSR_VERSION=3.1` only in launcher defaults so FSR 4.1.2 ML fallback does not bottleneck Ultra Quality.
- **FG-Safe DCC/HTILE (`LARP_KEEP_SRV_LAYOUT=1`)**: `crates/larp-gpu/src/dlssfg.rs` must use `barriers::bracket_in_list_or_srv` so Frame Generation still copies depth and motion vectors when their layout was established in an earlier command list.
- **Per-Console `LARP_SUBMIT_AHEAD`**:
  - Series X: `LARP_SUBMIT_AHEAD=0` (prevents 184 ms single-thread queue stall across ~45 submissions/frame).
  - Series S: `LARP_SUBMIT_AHEAD=1` (disabling regresses Series S mean FPS from 33.1 to 30.1).
- **Queue, Bandwidth & Input-Lag Defaults**:
  - `LARP_THIN_PRIORITY=above` (not `demand`, which caused 8,848 boost syscalls/frame), `LARP_THIN_BOOST=highest`, `LARP_THIN_THREADS=6`.
  - `LARP_SEND_AS_PREPARED=1`, `LARP_SEND_AS_PREPARED_MIN_WEIGHT=160`, `LARP_SEND_AS_PREPARED_PARTS=2`.
  - `LARP_HEAP_DIRECT=1`, `LARP_OBJECT_DIRECT=1`, `LARP_HEAP_GAP=4096`, `LARP_RT_FAST_TRACE=all`, `LARP_SPARSE_CHECK=0`, `LARP_WAIT_SPIN_US=0`.
  - `LARP_ANISOTROPY=0` on RDNA 3.5 UMA (do not force 16x), `LARP_MIP_BIAS=0`.
  - `LARP_EVEN_PACING=0` with `anti_lag=on` in presets to avoid input lag; `LARP_FG_PAUSE_SPEED=0` so FG stays active while driving.
- **Visual & Gameplay Guardrails**:
  - Keep `vignette = on`, `aim_vignette = on`, and `dark_edges = on` (yellow combat threat indicator).
  - Keep `draw_scale >= 50%` and `lod_scale >= 0.5` to prevent close-range NPC pop-in.
  - Leave `rt_directional_shadows`, `rt_local_shadows`, and `global_illumination_quality` at safe values (`low` or `default`, never strip in ways that cause black/flickering shadows).
- **Hardware & Thermal Limits**:
  - AMD XDNA 2 NPU (`ComputeAccelerator`) cannot run DXIL shaders or FSR and steals shared package TDP from the Radeon 8060S.
  - On ROG Flow Z13, 94.9 C TjMax is the main ceiling; disabling CPU boost and raising fan curves frees GPU clocks.

## 3. Benchmarking & Profiling
- Use `tools/BENCHMARK_SERIES_X.cmd` and `tools/BENCHMARK_SERIES_S.cmd` (or `scripts/bench-z13.ps1 -Console series-x|series-s`).
- Use `tools/PROFILE_GPU_SERIES_X.cmd` / `tools/PROFILE_GPU_SERIES_S.cmd` (`LARP_CARD_TIMES=1`) to inspect per-pass GPU timings and queue bubbles.

## 4. Release Packaging Runbook (Every New Version)
1. Update `CHANGELOG.md` with the new `X.Y.Z-strix` section; keep `README.md` concise with links to `CHANGELOG.md` and GitHub Releases.
2. Write release-page notes to `dist/RELEASE_NOTES_vX.Y.Z-strix.md`.
3. Run `.\scripts\package-strix.ps1 -Version vX.Y.Z` to build `x86_64-v3` (`target-v3`) and `znver5` (`target`) Fat-LTO binaries, bundle `presets/`, `scripts/`, `VODKA_STRIX.cmd`, and `PLAY_SERIES_*.cmd`, and generate `dist/SHA256SUMS.txt`.
4. Verify ZIP entries (`presets/*.ini`, `scripts/*.ps1`, `vodka.exe`, `.cmd` runners) and `git diff --stat`.
5. Show the diff and exact `git add` / `commit` / `tag` / `push` + GitHub Release upload instructions before pushing.
