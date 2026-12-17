# vodka-strix

An AMD **RDNA 3.5 & Unified Memory Architecture (UMA)** optimized fork of [vodka-rdna](https://github.com/VGLALALA/vodka-rdna) (itself forked from [skuza-oss/vodka](https://github.com/skuza-oss/vodka)), built to run the Xbox Series compatibility layer smoothly on modern AMD APUs—specifically **Strix Halo** (Ryzen AI Max+ 395 / Radeon 8060S, `0x1586`) and **Strix Point** (Radeon 890M/880M, `0x150E`), as well as discrete RDNA 3/4 Radeon GPUs—from **your own copy**.

> **This repository contains no game files, game code, game assets, saves, caches, replacement shaders, or proprietary SDK binaries.** You need your own copy of the title and the official runtime redistributables. This project is independent of any game developer or publisher.

---

## Why `vodka-strix` Exists

Out of the box, existing AMD compatibility builds treat Strix Halo (`0x1586`) and Strix Point (`0x150E`) APUs like legacy discrete PCIe cards with conservative fallback workarounds:

1. **Forced Strict Float Math (`strict_fp = true`, `FAST_MUL_LEGACY` off)**: Upstream `vodka-rdna` only whitelisted discrete RX 9000 (RDNA 4) PCI device IDs for full fast-FP DXIL emission. RDNA 3.5 APUs fell into the conservative fallback bucket across all 44,726 translated shaders, bloating ALU instruction counts.
2. **Redundant UMA Staging Copies (`LARP_OBJECT_DIRECT = 0` by default)**: On Unified Memory Architecture (LPDDR5X-8533 shared between CPU and GPU), staging write-combined and coherent buffer objects through `D3D12_HEAP_TYPE_UPLOAD` -> Copy Queue -> `D3D12_HEAP_TYPE_DEFAULT` burns unified memory bandwidth twice across the exact same physical RAM chips.
3. **Full-Traversal Shadow/Occlusion Ray Queries**: Inline opaque-triangle ray queries that only evaluate a boolean hit (`!site.needs_t()`) traversed the full BVH instead of stopping at the first opaque triangle hit.
4. **Heavy Default AMD Shader Handicaps & FG Speed Pausing**: Default `LARP_COHERENT_VIEWS=1`, `LARP_KILLS_GO_ON=all`, `LARP_BVH_FENCES=1`, and `LARP_FG_PAUSE_SPEED=10.0` hammer the 32 MB Infinity Cache and pause FSR Frame Generation up to 90% of the time while driving.

---

## What Changed in `vodka-strix`

### 1. RDNA 3.5 (`0x1586` / `0x150E`) Native Shader Path (`crates/larp-shader`)
- Added `rdna3_5_device(device: u32)` matching **Strix Halo (`0x1586`)** and **Strix Point (`0x150E`)**.
- Enabled full fast floating-point math (`strict_fp = false`, `FAST_MUL_LEGACY` + `FAST_FP`, `shader_opt = 16383`) by default on RDNA 3.5 alongside RDNA 4, verified clean with zero `amdxc64.dll` compiler crashes and zero black-patch artifacts.
- **Automatic FSR 3.1 Analytical Upscaler on RDNA 3.5 (`crates/larp-gpu/src/fsr.rs`, `host.rs`)**: RDNA 3.5 APUs lack RDNA 4 FP8 WMMA hardware, so FSR 4.1.2's ML fallback bottlenecks Ultra Quality (`1472x832 -> 1080p`). `vodka-strix` now auto-pins FSR 3.1.6 on RDNA 3.5 when `LARP_FSR_VERSION` is unset (overrideable via `LARP_FSR_VERSION=4` or `default`).
- **Even FSR Frame Generation Pacing (`scripts/play-strix.ps1`)**: Enables `LARP_FSR_FG_PROXY=1` and `LARP_EVEN_PACING=1` alongside `LARP_SUBRENDER_WORKERS=5` so AMD's FidelityFX swapchain pacer eliminates 30 fps judder while keeping the Async Compute queue active.

### 2. Automatic D3D12 UMA Zero-Copy Buffer Objects (`crates/larp-gpu`)
- Queries `D3D12_FEATURE_ARCHITECTURE1::UMA` at device creation in `crates/larp-gpu/src/host.rs` and logs `rdna3_5` + `is_uma` status.
- Auto-enables `LARP_OBJECT_DIRECT=1` on UMA hosts in `crates/larp-gpu/src/bufobj.rs` (still overrideable via `LARP_OBJECT_DIRECT=0`), placing CPU-written/GPU-read buffer objects directly in `D3D12_HEAP_TYPE_GPU_UPLOAD` memory to avoid redundant LPDDR5X copies.

### 3. Zen 5 / Strix Halo Release Profile & PGO (`Cargo.toml`, `.cargo/config.toml`)
- Added `[profile.z13]` (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`) with LLVM Profile-Guided Optimization (PGO) trained on live open-world driving workloads.
- Public releases ship both a portable **`x86-64-v3`** binary (works on any AVX2 CPU) and a native **`znver5`** binary (AVX-512 / Zen 5 tuned for Strix Halo & Strix Point).

---

## Measured Performance (ASUS ROG Flow Z13 — Ryzen AI Max+ 395 / Radeon 8060S)

Measured on **AMD Ryzen AI Max+ 395** (16C/32T Zen 5), **Radeon 8060S** (40 RDNA 3.5 CUs, `0x1586`), **64 GB LPDDR5X-8533** (32 GB UMA VRAM / 32 GB RAM), **1920x1080**, Series S profile, Hardware Ray Tracing ON, FSR 4.1.2 + FSR 3.1.6 2x Frame Generation:

| Configuration | Native FPS (Dense Open World) | 2x FSR FG Shown FPS | Visual / Thermal Notes |
| :--- | ---: | ---: | :--- |
| Stock `vodka-rdna` baseline (80W Aggressive CPU Boost) | 16 – 21 fps | 32 – 42 fps (pauses while driving) | Thermal throttled at 95.9°C after 60s; FG paused up to 90% |
| **`vodka-strix` (FSR Performance + VRS + 65W Boost Off)** | **30 – 48 fps** | **62 – 83 fps** | 0 late/dropped frames, 89–93°C sustained |
| **`vodka-strix` v1.2.0 Series S (FSR 3.1.6 Ultra Quality, FG-Safe DCC/HTILE)** | **33.1 fps mean / 31.4 med** *(23.9 fps 1% low)* | **52 – 58 fps** *(Anti-Lag 2 ON)* | Unlocked F10 upscaler menu, 50% draw_scale / 0.5 lod_scale |
| **`vodka-strix` v1.2.0 Series X (FSR 3.1.6 Ultra Quality, FG-Safe DCC/HTILE)** | **33.2 fps mean / 29.5 med** *(21.7 fps 1% low)* | **55 – 65 fps** *(Anti-Lag 2 ON)* | Unlocked F10 upscaler menu, direct submit, 74,713-frame verified |

---

## Recommended Strix Halo / Handheld APU Tuning

1. **Recommended Environment Variables** (used in `scripts/play-strix.ps1`):
   ```powershell
   $env:LARP_RESOLUTION = '1920x1080'   # or 1920x1200 for native 16:10 panels
   $env:LARP_FRAME_RATE = '60'
   $env:LARP_SUBRENDER_WORKERS = '5'
   $env:LARP_FSR_VERSION = '3.1'
   $env:LARP_HEAP_DIRECT = '1'
   $env:LARP_OBJECT_DIRECT = '1'
   $env:LARP_AMD_FAST_FP = '1'
   $env:LARP_WAVE_LANES = '64'          # Native Wave64 avoids split_lds overhead on RDNA 3.5
   $env:LARP_COHERENT_VIEWS = '0'
   $env:LARP_KILLS_GO_ON = '0'
   $env:LARP_BVH_FENCES = '1'           # Prevents AMD BVH atomic race / 0x887A0006 GPU hang
   $env:LARP_HEAP_FIRST_LANE = '1'      # Prevents AMD Windows amdxc64 0x887A0006 device removal on long sessions
   $env:LARP_RT_FAST_TRACE = '1'
   $env:LARP_MIP_BIAS = '-0.5'
   $env:LARP_LAZY_PIPELINES = '1'
   $env:LARP_PIPELINE_WAIT_MS = '4'
   $env:LARP_THIN_PRIORITY = 'above'
   $env:LARP_THIN_BOOST = 'highest'
   $env:LARP_FG_PAUSE_SPEED = '0'       # Prevents FG from disabling while driving
   $env:LARP_FSR_FG_PROXY = '1'
   $env:LARP_EVEN_PACING = '1'
   ```
2. **Preventing Shared-TDP Thermal Throttling on Compact APUs (ROG Flow Z13, handhelds)**:
   Because CPU frame prep only takes 5–7 ms on Zen 5, leaving **CPU Boost on Aggressive** wastes power and heat-soaks the shared vapor chamber to TjMax (95°C+), cutting Radeon 8060S clocks in half after 60 seconds.
   - Set **CPU Boost = Disabled** (in G-Helper / Power Options) and cap **SPL / sPPT = 65W** with aggressive fan curves at 80°C+. This keeps the die at ~90–94°C and hands the entire thermal budget to the GPU.

---

## Quick Start Tutorial

### 1. Choose the Right Release ZIP
- **`vodka-strix-v1.2.0-x86_64-v3.zip` (Recommended for most PCs)**: Portable AVX2 build. Runs on any modern AMD Ryzen (3000–9000, ROG Ally, Legion Go, Strix Point, Strix Halo) or Intel Core (6th–15th gen) CPU.
- **`vodka-strix-v1.2.0-znver5.zip` (Zen 5 Native)**: Compiled with `-C target-cpu=znver5` (AVX-512) specifically for **Ryzen AI Max+ 395 (Strix Halo)**, **Ryzen AI 300 (Strix Point)**, and **Ryzen 9000** CPUs. *(Do not use on older Zen 2/3 or non-AVX-512 CPUs.)*

### 2. Extract & Run `VODKA_STRIX.cmd`
1. Extract the ZIP to its own folder **outside** your game directory.
2. Double-click **`VODKA_STRIX.cmd`** for the all-in-one menu:
   - **Option 6** downloads and SHA-256 verifies D3D12 Agility SDK, AMD FidelityFX, SDL3, and compatible replacement shaders (`scripts\get-runtimes.ps1`).
   - **Option 7** migrates `game-path.txt`, runtimes, saves, and settings from another runner folder (`vodka-rdna`, `larp`, or `%LOCALAPPDATA%\larp`).
   - **Option 8** upgrades `vodka-strix` in-place from the latest GitHub release (SHA-256 verified) while preserving your `game-path.txt`, runtimes, saves, and settings.
   - Or double-click **`PLAY_SERIES_S.cmd`** / **`PLAY_SERIES_X.cmd`** directly for one-click launch with pre-tuned `presets\` profiles.

On first launch, it asks for your game folder once and remembers it in `game-path.txt`. Or launch from PowerShell directly:
```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\play-strix.ps1 -Game 'D:\Games\YourTitleFolder' -Console series-s
powershell -ExecutionPolicy Bypass -File .\scripts\play-strix.ps1 -Game 'D:\Games\YourTitleFolder' -Console series-x
```
- The first launch uses `LARP_LAZY_PIPELINES=1` + `LARP_PIPELINE_WAIT_MS=4` so you can enter the world quickly without waiting 20+ minutes upfront; shaders cache automatically as you explore.
- If you prefer pre-compiling the entire shader cache once offline before playing, use **Option 5** in `VODKA_STRIX.cmd` or run:
  ```powershell
  powershell -ExecutionPolicy Bypass -File .\scripts\play-strix.ps1 -Game 'D:\Games\YourTitleFolder' -PrepareOnly
  ```

### 4. Updating or Switching from Another Runner
- **Built-in Upgrader**: Run `VODKA_STRIX.cmd` -> **Option 8** (`Upgrade vodka-strix to Latest GitHub Release`). It fetches the latest `x86_64-v3` or `znver5` ZIP from GitHub, verifies `SHA256SUMS.txt`, and updates `vodka.exe`, `.cmd` launchers, `scripts\`, and `presets\` without touching your `game-path.txt`, runtimes, saves, or existing `settings-*.ini` profiles.
- **Migrating from `vodka-rdna` / `larp`**: Run `VODKA_STRIX.cmd` -> **Option 7** to copy over your `game-path.txt`, saves, and runtime folders.

### 5. Recommended In-Game `F10` Settings (1080p)
- **Upscaler**: `FSR` -> **`Ultra Quality`** (or `Quality` / `Balanced` if you want 75–85+ FG FPS in dense downtown areas)
- **Upscaler Sharpening**: `0.5` – `1.0` (pairs with `LARP_MIP_BIAS=-0.5` for razor-sharp textures at zero GPU cost)
- **Frame Generation**: `FSR` -> **`2x`** (with `LARP_FG_PAUSE_SPEED=0` so it never turns off while driving)
- **Density / Draw Scale**: `crowd_density = 65%`, `traffic_density = 65%`, `draw_scale = 70%`
- **Safe GPU Savers (`[untested]` in `settings.ini`)**: `vrs_enabled = on`, `rt_dynamic_shadows = off`, `reflection_quality = low`, `volumetrics_quality = low`. *(Leave `rt_directional_shadows`, `rt_local_shadows`, and `global_illumination_quality` at `default` so shadows never flicker or turn black.)*

---

## Engineering Insights (What Actually Moved the Needle)

During live profiling on the ASUS ROG Flow Z13 (Ryzen AI Max+ 395 / Radeon 8060S), several non-obvious bottlenecks stood out:

1. **Wave64 beats Wave32 on RDNA 3.5 here (`LARP_WAVE_LANES=64`)**: Console shaders are natively authored for 64-lane waves. Forcing `LARP_WAVE_LANES=32` splits shaders into two 32-lane waves and injects extra LDS barriers (`split_lds`), costing 3–5 FPS on the Radeon 8060S.
2. **Driving FPS drops were often FG silently pausing (`LARP_FG_PAUSE_SPEED=0`)**: Upstream defaults to pausing FSR Frame Generation whenever camera speed exceeds `10.0` m/s—which turned FG off up to **90%** of the time while driving. Setting `LARP_FG_PAUSE_SPEED=0` and `LARP_FSR_FG_PROXY=0` keeps 2x FG smoothly active with `0 late and left out` frames.
3. **Keep `LARP_BVH_FENCES=1` and `LARP_HEAP_FIRST_LANE=1` ON for long sessions**: Disabling them saves <0.3 ms/frame but triggers AMD Windows driver `0x887A0006` (`DXGI_ERROR_DEVICE_REMOVED`) after 15–50 minutes of play.
4. **Shared-TDP Thermal Throttling on Compact APUs**: On a single-package APU like Strix Halo, aggressive CPU boosting (`5.0+ GHz` across 16 cores) cooks the die to 95.9°C TjMax within 60 seconds and halves GPU clocks—even though CPU frame prep only takes 5–7 ms. Disabling CPU Boost and capping SPL/sPPT to ~65W with an 80°C+ fan curve keeps temps at 90–94°C and holds 30–48 native / 65–83 FG FPS indefinitely.

---

## Build from Source

Requires Rust (`rust-toolchain.toml`), Visual Studio 2022 Build Tools (C++ x64 workload + Windows SDK), and `dxc.exe`.

```powershell
# Portable x86-64-v3 build (all AVX2 CPUs)
cargo build --profile z13 -p larp

# Native Zen 5 (Strix Halo / Strix Point) Fat LTO build
$env:RUSTFLAGS = "-C target-cpu=znver5 -C llvm-args=-unroll-threshold=300"
cargo build --profile z13 -p larp
```

---

## Changelog

### `v1.2.0-strix`
- **All-in-One Launcher, Migrator & Auto-Upgrader (`VODKA_STRIX.cmd`, `scripts/vodka-strix.ps1`)**: Unified interactive menu to launch Series S/X, benchmark, pre-compile shaders, download runtimes, migrate saves/runtimes from `vodka-rdna` or `larp`, and upgrade in-place from GitHub Releases with SHA-256 verification.
- **Unlocked `F10` Upscaler Menu (`crates/larp-gpu/src/fsr.rs`, `scripts/play-strix.ps1`)**: Removed the hardcoded RDNA 3.5 FSR version auto-pin and `LARP_UPSCALER_SCALE` lock so every upscaler and quality mode in `F10` is freely selectable.
- **FG-Safe DCC/HTILE Preservation (`crates/larp-gpu/src/barriers.rs`, `dlssfg.rs`)**: Added `bracket_in_list_or_srv` so `LARP_KEEP_SRV_LAYOUT=1` preserves hardware DCC/HTILE compression on RDNA 3.5 without breaking FSR Frame Generation input copies.
- **RDNA 3.5 Sampler & Bandwidth Tuning (`crates/larp-gpu/src/sampler.rs`)**: Stopped forcing 16x anisotropic filtering on RDNA 3.5 UMA, raised `LARP_HEAP_GAP=4096`, enabled `LARP_RT_FAST_TRACE=all`, and set `LARP_EVEN_PACING=0` with `anti_lag=on` for lower input latency.
- **Bundled Per-Console Presets (`presets/settings-series-s.ini`, `presets/settings-series-x.ini`)**: Seeded tuned Ultra Quality presets on first launch (33.2 mean FPS Series X, 33.1 mean FPS Series S at 1080p Ultra Quality).

### `v1.1.0-strix`
- **Auto-Pin FSR 3.1.6 on RDNA 3.5 APUs (`crates/larp-gpu/src/fsr.rs`, `host.rs`)**: Automatically selects the analytical FSR 3.1.6 upscaler on Strix Halo (`0x1586`) and Strix Point (`0x150E`) when `LARP_FSR_VERSION` is unset, avoiding FSR 4.1.2's heavy non-FP8 ML fallback (overrideable with `LARP_FSR_VERSION=4` or `default`).
- **Even FSR Frame Generation Swapchain Pacing (`scripts/play-strix.ps1`)**: Enabled `LARP_FSR_FG_PROXY=1` and `LARP_EVEN_PACING=1` so AMD's FidelityFX swapchain pacer spaces generated and real frames evenly, eliminating 30 fps judder.
- **One-Click Series S & Series X Runners (`PLAY_SERIES_S.cmd`, `PLAY_SERIES_X.cmd`)**: Added double-click launchers that prompt once for your game folder and save it to `game-path.txt`.
- **Per-Console Series S / Series X Tuning**: Automatically configures `LARP_SUBRENDER_WORKERS=5` + `LARP_SUBMIT_AHEAD=1` for Series S (36–40 fps native, 65–74 fps 2x FG) and `LARP_SUBRENDER_WORKERS=8` + `LARP_SUBMIT_AHEAD=0` for Series X (31.3 fps mean, avoiding the 147-submission single-thread queue stall).
- **Repo & Release Layout Compatibility**: `play-strix.ps1` now detects both extracted release ZIP layouts (`vodka.exe` beside `scripts\`) and repo checkouts (`runtime-z13\vodka.exe` + sibling `vodka-z13-data`).

### `v1.0.0-strix`
- Initial RDNA 3.5 (`0x1586` / `0x150E`) native fast-FP shader path (`strict_fp = false`, `FAST_MUL_LEGACY`, `shader_opt = 16383`).
- First-hit opaque-triangle ray query optimization (`RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH`) for boolean occlusion queries.
- Automatic D3D12 UMA zero-copy buffer object placement (`LARP_OBJECT_DIRECT=1` on UMA hosts).
- Zen 5 (`znver5`) and portable `x86-64-v3` Fat LTO release builds (`[profile.z13]`) with `play-strix.ps1`.

---

## License & Credits

`vodka-strix` is licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE). Every binary release corresponds to an exact tagged source commit in this repository.

- **Contributors**: [rvsvxx](https://github.com/rvsvxx), **Antigravity** (architecture profiling, RDNA 3.5 / UMA patches, telemetry & release engineering).
- **[VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna)**: Direct upstream AMD Radeon fork and compiler crash fixes.
- **[skuza-oss/vodka](https://github.com/skuza-oss/vodka)**: Upstream high-performance Windows D3D12 compatibility layer.
- **[larpcity/larp](https://github.com/larpcity/larp)**, **VIctory**, **Darner**, **GIMZZY**, **OceanDrive**, **VI-Ultrawide**, and all upstream contributors.
