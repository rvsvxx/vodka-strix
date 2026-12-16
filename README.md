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
- Added `RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH` (`0x04`) alongside `RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES` (`0x200`) in `Lower::ray_query` for opaque-triangle inline queries that only test boolean occlusion (`!site.needs_t()`), preserving bit-exact shadow/AO results while cutting BVH traversal work.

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
| **`vodka-strix` (FSR Ultra Quality + Sharpness 1.0 + Mip Bias -0.5)** | **31 – 36 fps** *(28 fps @ 9.2k draws)* | **65 – 71 fps** *(55 fps @ 9.2k draws)* | 0 late/dropped frames, razor-sharp 1080p, zero shadow flicker |

---

## Recommended Strix Halo / Handheld APU Tuning

1. **Recommended Environment Variables** (used in `scripts/play-strix.ps1`):
   ```powershell
   $env:LARP_RESOLUTION = '1920x1080'   # or 1920x1200 for native 16:10 panels
   $env:LARP_FRAME_RATE = '60'
   $env:LARP_SUBRENDER_WORKERS = '8'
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
   $env:LARP_FSR_FG_PROXY = '0'
   $env:LARP_EVEN_PACING = '0'
   ```
2. **Preventing Shared-TDP Thermal Throttling on Compact APUs (ROG Flow Z13, handhelds)**:
   Because CPU frame prep only takes 5–7 ms on Zen 5, leaving **CPU Boost on Aggressive** wastes power and heat-soaks the shared vapor chamber to TjMax (95°C+), cutting Radeon 8060S clocks in half after 60 seconds.
   - Set **CPU Boost = Disabled** (in G-Helper / Power Options) and cap **SPL / sPPT = 65W** with aggressive fan curves at 80°C+. This keeps the die at ~90–94°C and hands the entire thermal budget to the GPU.

---

## Quick Start (Portable)

1. Download the release ZIP (`vodka-strix-x86_64-v3.zip` or `vodka-strix-znver5.zip`) and extract it to a folder outside your game directory.
2. Fetch the official runtimes (Direct3D 12 Agility SDK, AMD FidelityFX, SDL3) and compatible replacement shaders using `.\scripts\get-runtimes.ps1`.
3. Launch with:
   ```powershell
   .\scripts\play-strix.ps1 -Game 'D:\Games\YourTitleFolder'
   ```

## Build from Source

Requires Rust (`rust-toolchain.toml`), Visual Studio 2022 Build Tools (C++ x64 workload + Windows SDK), and `dxc.exe`.

```powershell
# Portable x86-64-v3 build (all AVX2 CPUs)
cargo build --release -p larp

# Native Zen 5 (Strix Halo / Strix Point) Fat LTO build
cargo build --profile z13 -p larp
```

---

## License & Credits

`vodka-strix` is licensed under **GPL-3.0-or-later**. See [LICENSE](LICENSE). Every binary release corresponds to an exact tagged source commit in this repository.

- **[VGLALALA/vodka-rdna](https://github.com/VGLALALA/vodka-rdna)**: Direct upstream AMD Radeon fork and compiler crash fixes.
- **[skuza-oss/vodka](https://github.com/skuza-oss/vodka)**: Upstream high-performance Windows D3D12 compatibility layer.
- **[larpcity/larp](https://github.com/larpcity/larp)**, **VIctory**, **Darner**, **GIMZZY**, **OceanDrive**, **VI-Ultrawide**, and all upstream contributors.
