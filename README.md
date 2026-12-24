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
- **Even FSR Frame Generation Pacing (`scripts/play-strix.ps1`)**: Enables `LARP_FSR_FG_PROXY=1` and `LARP_EVEN_PACING=0` with `anti_lag=on` for low input latency, and keeps `LARP_SUBMIT_AHEAD=1` (Series S) / `0` (Series X) based on A/B frame-time profiling.
- **FIFO Realtime DirectStorage Streaming (`crates/larp-hle/src/modules/dstorage.rs`, v1.3.0-strix)**: Drains priority-class-3 realtime streaming ring queues in FIFO submission order ahead of weighted round-robin stalls (`LARP_DSTORAGE_BARRIER_PRIO=1`, default on; `0`/`off` disables).
- **2 MB Large Pages (`scripts/play-strix.ps1`, `scripts/vodka-strix.ps1`, v1.3.0-strix)**: Automatically enables `MIMALLOC_ALLOW_LARGE_OS_PAGES=1` on systems with more than 16 GB RAM, with **Option 9** in `VODKA_STRIX.cmd` to check `SeLockMemoryPrivilege` and open `secpol.msc` for one-time setup.
- **Deferred Helper Wakeup & Opt-In DCC/HTILE (`crates/larp-gpu`)**: Releases `pool.lock` before waking helpers in `heappass.rs`, and keeps `bracket_in_list_or_srv` available as opt-in (`LARP_KEEP_SRV_LAYOUT=1` stays off by default after 1440p A/B testing measured 22.7 fps on vs 23.8 fps off).

### 2. Automatic D3D12 UMA Zero-Copy Buffer Objects (`crates/larp-gpu`)
- Queries `D3D12_FEATURE_ARCHITECTURE1::UMA` at device creation in `crates/larp-gpu/src/host.rs` and logs `rdna3_5` + `is_uma` status.
- Auto-enables `LARP_OBJECT_DIRECT=1` on UMA hosts in `crates/larp-gpu/src/bufobj.rs` (still overrideable via `LARP_OBJECT_DIRECT=0`), placing CPU-written/GPU-read buffer objects directly in `D3D12_HEAP_TYPE_GPU_UPLOAD` memory to avoid redundant LPDDR5X copies.

### 3. Zen 5 / Strix Halo Release Profile (`Cargo.toml`, `.cargo/config.toml`)
- Added `[profile.z13]` (`lto = "fat"`, `codegen-units = 1`, `panic = "abort"`) for maximum hot-path inlining across `larp-hle` and `larp-gpu`.
- Public releases ship both a portable **`x86-64-v3`** binary (works on any AVX2 CPU) and a native **`znver5`** binary (AVX-512 / Zen 5 tuned for Strix Halo & Strix Point).
- Includes an experimental `scripts/build-pgo-z13.ps1` scaffold (automatic exit flushing under MSVC Fat-LTO is deferred to a future release; v1.3.0-strix release binaries are non-PGO Fat-LTO).

---

## Measured Performance (ASUS ROG Flow Z13 — Ryzen AI Max+ 395 / Radeon 8060S)

Measured on **AMD Ryzen AI Max+ 395** (16C/32T Zen 5), **Radeon 8060S** (40 RDNA 3.5 CUs, `0x1586`), **64 GB LPDDR5X-8533** (32 GB UMA VRAM / 32 GB RAM), Hardware Ray Tracing ON, motion blur ON. All gameplay numbers below are **gameplay-only (22–100 ms frames after 30 s warmup)** from `scripts/bench-z13.ps1`, excluding 16.67 ms menu/loading frames so medians are not skewed.

| Configuration | Gameplay Mean / Median FPS | 1% Low / Longest Frame | Notes |
| :--- | ---: | ---: | :--- |
| Stock `vodka-rdna` baseline (1080p, 80W Aggressive Boost) | 16 – 21 fps | — | Thermal throttled at 95.9°C after 60 s; FG paused up to 90% |
| `vodka-strix` **1080p** Series X long run (36,094 gp frames) | **30.6 fps** / 30.8 med (32.71 ms) | 23.3 fps / 308.9 ms | `frametimes-series-x-20261219-032735.csv` |
| `vodka-strix` **1080p** Series X (9,000 gp frames) | **34.3 fps** / 33.8 med (29.14 ms) | 26.7 fps / 434.9 ms | `frametimes-series-x-20261219-014943.csv` |
| `vodka-strix` **1080p** Series X (5,494 gp frames) | **34.5 fps** / 36.0 med (29.00 ms) | 27.1 fps / 148.0 ms | `frametimes-series-x-20261219-020556.csv` |
| `v1.3.0-strix` **1440p** Series S (FSR Balanced, XeSS 2x FG, no Large Pages) | **23.7 – 23.8 fps** / 23.3 med (41.95 – 42.19 ms) | 19.7 – 19.8 fps / 254.4 ms | `205318` / `210006`; ~31 ms render + ~6.1 ms XeSS FG |
| `v1.3.0-strix` **1440p** Series S (FSR Balanced, XeSS 2x FG, **2 MB Large Pages**) | **24.2 fps** / 23.5 med (41.25 ms) | 19.8 fps / **228.4 ms** | `214233` (2,455 gp frames); +0.4–0.5 fps, -26 ms max hitch |
| `v1.3.0-strix` **1440p** Series S A/B (`LARP_SUBMIT_AHEAD=0`) | 23.0 fps / 23.0 med (43.56 ms) | 19.4 fps / — | `210418`; reverted back to `1` on Series S |
| `v1.3.0-strix` **1440p** Series S A/B (`LARP_KEEP_SRV_LAYOUT=1`) | 22.7 fps / 22.8 med (44.06 ms) | 19.1 fps / 321.3 ms | `212001`; kept off by default |

> **Perceived FPS with Frame Generation**: At **1080p** (30–34 fps base), 2x Frame Generation delivers roughly **60–68 perceived fps**. At **1440p** FSR Balanced (~24 fps base), `LARP_CARD_TIMES=1` profiling showed ~31 ms real game rendering plus ~6.1 ms XeSS 2x FG interpolation per frame (`~48–50` perceived fps during heavy gameplay). **1920x1080** remains the default shipped resolution.

---

## Recommended Strix Halo / Handheld APU Tuning

1. **Recommended Environment Variables** (used in `scripts/play-strix.ps1`):
   ```powershell
   $env:LARP_RESOLUTION = '1920x1080'   # optional local override via resolution.txt
   $env:LARP_FRAME_RATE = '60'
   $env:LARP_ASYNC_COMPUTE = '1'
   $env:LARP_THIN_THREADS = '6'
   $env:LARP_TEXEVENT_THREADS = '2'
   $env:LARP_THIN_PRIORITY = 'above'
   $env:LARP_THIN_BOOST = 'highest'
   $env:LARP_SEND_AS_PREPARED = '1'
   $env:LARP_SEND_AS_PREPARED_MIN_WEIGHT = '160'
   $env:LARP_SEND_AS_PREPARED_PARTS = '2'
   $env:LARP_SUBMIT_AHEAD = if ($Console -eq 'series-x') { '0' } else { '1' }
   $env:LARP_HEAP_DIRECT = '1'
   $env:LARP_HEAP_GAP = '4096'
   $env:LARP_OBJECT_DIRECT = '1'
   $env:LARP_DSTORAGE_BARRIER_PRIO = '1'
   $env:LARP_RT_FAST_TRACE = 'all'
   $env:LARP_ANISOTROPY = '0'           # Avoid forcing 16x AF on RDNA 3.5 UMA bandwidth
   $env:LARP_MIP_BIAS = '0'
   $env:LARP_SPARSE_CHECK = '0'
   $env:LARP_WAIT_SPIN_US = '0'
   $env:LARP_AMD_FAST_FP = '1'
   $env:LARP_COHERENT_VIEWS = '0'
   $env:LARP_KILLS_GO_ON = '0'
   $env:LARP_BVH_FENCES = '1'           # Prevents AMD BVH atomic race / 0x887A0006 GPU hang
   $env:LARP_HEAP_FIRST_LANE = '1'      # Prevents AMD Windows amdxc64 0x887A0006 device removal on long sessions
   $env:LARP_LAZY_PIPELINES = '1'
   $env:LARP_PIPELINE_WAIT_MS = '4'
   $env:LARP_FSR_VERSION = '3.1'
   $env:LARP_FG_PAUSE_SPEED = '0'       # Prevents FG from disabling while driving
   $env:LARP_FSR_FG_PROXY = '1'
   $env:LARP_EVEN_PACING = '0'          # Paired with anti_lag=on to minimize input latency
   $env:MIMALLOC_ALLOW_LARGE_OS_PAGES = '1' # Auto-enabled on >16 GB RAM (requires SeLockMemoryPrivilege)
   ```
2. **Preventing Shared-TDP Thermal Throttling on Compact APUs (ROG Flow Z13, handhelds)**:
   Because CPU frame prep only takes 5–7 ms on Zen 5, leaving **CPU Boost on Aggressive** wastes power and heat-soaks the shared vapor chamber to TjMax (95°C+), cutting Radeon 8060S clocks in half after 60 seconds.
   - Set **CPU Boost = Disabled** (in G-Helper / Power Options) and cap **SPL / sPPT = 65W** with aggressive fan curves at 80°C+. This keeps the die at ~90–94°C and hands the entire thermal budget to the GPU.

---

## Quick Start Tutorial

### 1. Choose the Right Release ZIP
- **`vodka-strix-v1.3.0-x86_64-v3.zip` (Recommended for most PCs)**: Portable AVX2 build. Runs on any modern AMD Ryzen (3000–9000, ROG Ally, Legion Go, Strix Point, Strix Halo) or Intel Core (6th–15th gen) CPU.
- **`vodka-strix-v1.3.0-znver5.zip` (Zen 5 Native)**: Compiled with `-C target-cpu=znver5` (AVX-512) specifically for **Ryzen AI Max+ 395 (Strix Halo)**, **Ryzen AI 300 (Strix Point)**, and **Ryzen 9000** CPUs. *(Do not use on older Zen 2/3 or non-AVX-512 CPUs.)*

### 2. Extract & Run `VODKA_STRIX.cmd`
1. Extract the ZIP to its own folder **outside** your game directory.
2. Double-click **`VODKA_STRIX.cmd`** for the all-in-one menu:
   - **Option 6** downloads and SHA-256 verifies D3D12 Agility SDK, AMD FidelityFX, Intel XeSS, and SDL3 (`scripts\get-runtimes.ps1`).
   - **Option 7** migrates `game-path.txt`, runtimes, saves, and settings from another runner folder (`vodka-rdna`, `larp`, or `%LOCALAPPDATA%\larp`).
   - **Option 8** upgrades `vodka-strix` in-place from the latest GitHub release (SHA-256 verified) while preserving your `game-path.txt`, runtimes, saves, and settings.
   - **Option 9** checks `SeLockMemoryPrivilege` and opens `secpol.msc` for one-time **2 MB Large Pages** setup (>16 GB RAM).
   - Or double-click **`PLAY_SERIES_S.cmd`** / **`PLAY_SERIES_X.cmd`** directly for one-click launch with pre-tuned `presets\` profiles (1920x1080 default).

> **Shader Pack Note**: Upstream VODKA 0.9.1 `shader-replace` compute shaders cause horizontal shadow striping on RDNA 3.5. Keep your existing 1.2.1-compatible `shader-replace` pack.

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
- **Upscaler**: `FSR` -> **`Performance`** (default preset) or `Balanced` / `Quality` as desired (menu stays unlocked).
- **Upscaler Sharpening**: `0.3` – `1.0`
- **Frame Generation**: **`XeSS` -> `2x`** (recommended over FSR FG for cleaner image quality; `LARP_FG_PAUSE_SPEED=0` keeps FG active while driving).
- **Visual Guardrails**: Keep `vignette = on`, `aim_vignette = on`, and `dark_edges = on` (yellow combat threat indicator), and leave `rt_directional_shadows`, `rt_local_shadows`, and `global_illumination_quality` at `default` or `low`.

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

See [CHANGELOG.md](CHANGELOG.md) and [GitHub Releases](https://github.com/rvsvxx/vodka-strix/releases) for full release notes and version history.

---

## License & Credits

`vodka-strix` is licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE). Every binary release corresponds to an exact tagged source commit in this repository.

- **Contributors**: [rvsvxx](https://github.com/rvsvxx), **Antigravity** (architecture profiling, RDNA 3.5 / UMA patches, telemetry & release engineering).
- **[VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna)**: Direct upstream AMD Radeon fork and compiler crash fixes.
- **[skuza-oss/vodka](https://github.com/skuza-oss/vodka)**: Upstream high-performance Windows D3D12 compatibility layer.
- **[larpcity/larp](https://github.com/larpcity/larp)**, **VIctory**, **Darner**, **GIMZZY**, **OceanDrive**, **VI-Ultrawide**, and all upstream contributors.
