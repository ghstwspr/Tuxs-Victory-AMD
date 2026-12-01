# Tux's-Victory

A high-performance, community-driven **GDK / D3D12.X compatibility layer and shader recompiler** fork of [Marvisak/VIctory](https://github.com/Marvisak/VIctory), engineered for **Linux (Wine / Proton + vkd3d-proton)** and **Windows 10/11 (native D3D12)** across **AMD, Intel, and NVIDIA hardware**.

> **Asset Policy & License:** This repository contains **no game files, executables, shaders, or proprietary assets**. Everything runs strictly from locally supplied user files. Licensed under **GPL-3.0-or-later** ([LICENSE](LICENSE)); see [docs/asset-policy.md](docs/asset-policy.md). Not affiliated with or endorsed by any game developer or publisher.

---

## Hardware Compatibility (AMD, Intel & NVIDIA)

> **Note on Reference Benchmarks:** Our public development benchmarks are captured on a mid-range **6-core / 12-thread AMD Ryzen 5 3600X + Radeon RX 6700 XT (12 GB)** Linux rig to prove strong performance without flagship hardware. **Tux's-Victory is NOT locked to that rig** — the builds work across a wide range of **AMD and Intel CPUs** and **AMD, NVIDIA, and Intel GPUs** on both **Linux** and **Windows**.

### Choosing Your Binary Build

| Release Package | Target ISA | Compatible CPUs | Recommended For |
| :--- | :--- | :--- | :--- |
| **`tuxs-victory-*-x86_64-v3.zip`** *(Recommended)* | `x86-64-v3` (AVX2, FMA, BMI2, F16C — zero vendor-only instructions) | **Intel:** 4th-Gen Haswell through 14th-Gen Raptor Lake & Core Ultra 100/200 (Meteor / Arrow / Lunar Lake)<br>**AMD:** Ryzen 1000–9000 (Zen 1 through Zen 5), Threadripper, Steam Deck, ROG Ally, Legion Go, Strix Point / Strix Halo | **All Intel CPUs**, **AMD Zen 1**, and anyone wanting one portable binary across any modern x86-64 PC or handheld |
| **`tuxs-victory-*-znver2.zip`** | `znver2` (AVX2 + AMD Zen 2+ pipeline scheduling) | **AMD:** Ryzen 3000 / 4000 / 5000 / 6000 / 7000 / 8000 / 9000 (Zen 2, Zen 3, Zen 4, Zen 5), Steam Deck, ROG Ally, Legion Go | Optional tuning build for **AMD Zen 2 and newer** CPUs |

### GPU & OS Compatibility

| GPU Vendor | Supported Hardware | Linux Stack | Windows Stack |
| :--- | :--- | :--- | :--- |
| **AMD Radeon** | RDNA 1 (RX 5000), RDNA 2 (RX 6000 / Steam Deck / 680M), RDNA 3 (RX 7000 / 780M / 890M / 8060S), RDNA 4 (RX 9000) | Wine 11.23+ (or Proton) + `vkd3d-proton` + Mesa **RADV 26+** | Native Windows 10/11 D3D12 (Adrenalin drivers) |
| **NVIDIA GeForce** | RTX 20 / 30 / 40 / 50 series (and GTX 16 series, 8 GB+ VRAM recommended) | Wine 11.23+ (or Proton) + `vkd3d-proton` + NVIDIA Vulkan driver | Native Windows 10/11 D3D12 (Game Ready drivers) |
| **Intel Arc** | Arc A-Series (Alchemist), B-Series (Battlemage), and Arc iGPUs (Core Ultra) | Wine 11.23+ (or Proton) + `vkd3d-proton` + Mesa **ANV** | Native Windows 10/11 D3D12 (Intel Arc drivers) |

* **RAM / VRAM:** 16 GB system RAM minimum (32 GB recommended for comfortable OS headroom). 12 GB+ VRAM runs full texture budgets (`VICTORY_TEXTURE_BUDGET_MB=6144`); for 8 GB VRAM GPUs, lower `VICTORY_TEXTURE_BUDGET_MB=3072` and `VICTORY_CARD_BUFFERS_MB=512`.
* **CPU Scaling:** Because the runtime is predominantly CPU-bound on 6-core chips (reference RX 6700 XT GPU render time is only `21.7 ms/frame` at 1080p), faster **8-core+ CPUs** (AMD Zen 3/4/5 or Intel 12th–14th Gen / Core Ultra) scale cleanly above our reference 6-core benchmark numbers. On 8C/16T+ CPUs you can raise `VICTORY_THIN_THREADS=6` or `8`.

---

## Controller & Keyboard Controls

Both **controllers** and **keyboard + mouse** work out of the box and are verified directly against `crates/victory-hle/src/modules/gameinput.rs`.

### Controllers (XInput)
* **Supported Controllers:** Xbox One / Series X\|S (native), PlayStation DualSense & DualShock 4 (native via Linux `hid-playstation` + Wine XInput, Steam Input, or DS4Windows on Windows), Nintendo Switch Pro, and integrated handheld controls (Steam Deck, ROG Ally, Legion Go).
* **Up to 4 XInput slots** with hardware vibration/rumble (`XInputSetState`).
* **Seamless Controller + Keyboard Hot-Swap (`VICTORY_ONE_PAD=1`, enabled by default):** Merges all connected host controllers together with the keyboard/mouse stand-in pad into one always-present gamepad. You can start on keyboard and pick up a controller mid-session (or use both) without triggering "controller disconnected" popups. Set `VICTORY_ONE_PAD=0` to expose each host controller slot as a separate device.
* **Linux / Wine Note:** Ensure `xinput1_4` is left on Wine's built-in implementation so Linux `hidraw`/`evdev` gamepads map straight through to XInput.

### Keyboard-to-Gamepad Mapping

| Action (Gamepad) | Keyboard Key | Notes |
| :--- | :---: | :--- |
| **Left Stick (Move)** | `W` / `A` / `S` / `D` | Up / Left / Down / Right |
| **Right Stick (Camera)** | `I` / `J` / `K` / `L` | Or toggle Mouse-Look with **`F8` / Middle Click** |
| **A Button** | `Enter` | Confirm / Jump / Sprint |
| **B Button** | `Backspace` | Cancel / Back |
| **X Button** | `X` | Face button X |
| **Y Button** | `Y` | Face button Y |
| **D-Pad** | `Up` / `Down` / `Left` / `Right` | Arrow keys |
| **Left Bumper (LB)** | `Q` | Left shoulder |
| **Right Bumper (RB)** | `E` | Right shoulder |
| **Left Trigger (LT)** | `Z` | Also **Right Mouse Button** during mouse camera capture |
| **Right Trigger (RT)** | `C` | Also **Left Mouse Button** during mouse camera capture |
| **Left Stick Click (L3)** | `F` | Left thumb click |
| **Right Stick Click (R3)** | `H` | Right thumb click |
| **Menu (Start)** | `Esc` | Pause / Menu |
| **View (Back / Select)** | `Tab` | View / Map |

### Mouse-Look & Built-In Overlay Hotkeys

| Hotkey | Function | Environment Overrides |
| :---: | :--- | :--- |
| **`F8`** or **Middle Mouse Click** | Toggle cursor-locked **Mouse-Look Camera** (Mouse → Right Stick with analog deadzone lift; **LMB** → RT, **RMB** → LT). Automatically releases if the window loses focus. | `VICTORY_MOUSE_SENS=1.0` (multiplier)<br>`VICTORY_MOUSE_CAMERA=0` (disable) |
| **`F1`** | Open / close the in-game **Settings Overlay** (navigate with Arrow keys + `Enter`, close with `F1` or `Esc`). Suppresses game input while open. | — |
| **`F3`** | Toggle the **Diagnostics / Performance Panel** *(diagnostics builds)*. | — |

---

## Release Highlights (`release-20261130-s64f`)

### Key Optimizations Included
* **Wine / Linux / Cross-Vendor Core Wins:**
  * Self-verified inline x86-64 TEB TLS fast-path (`tlsfast.rs`), bypassing `TlsGetValue` overhead on `x86_64-pc-windows-gnu` builds
  * `VirtualQuery` reservation fallback + `QueryVirtualMemoryInformation` `Flags==0` fallback + 256-hop committed walk, enabling native reservation-based write-watch on Wine 11.23+
  * `O(log N)` `RwLock` `HOLES_ASKED` / `PLACEHOLDERS` tracking (eliminating linear BTreeMap scan cache misses)
  * `VICTORY_WINE_PRIVATE_32BIT=1`, VRAM-backed Port #5 CBVs (`VICTORY_PORT_CBV=1`), Port #2 store-patched descriptor tracking, Port #7 fine-grained journal, async upload queue, and native D3D12 Enhanced Global Barriers (`VICTORY_ENHANCED_BARRIERS=1`)
  * Unified-memory copy-back classes (`#3838`), lazy compare/narrow, 64-slot range memo (`#3818`), lock-free view slab, `VICTORY_UAV_FOLD=1`, and `VICTORY_TABLE_STAGES=1` (now **enabled by default**; `VICTORY_TABLE_STAGES=0` to disable)
* **s64e + s64f CPU & Memory Throughput Wins:**
  * **Runtime-checked AVX2 `clzero_stub`** (`console_insn.rs`): hoisted prologue/epilogue, 2x32B `vmovdqa` per 64B cache line, preserving all registers and flags
  * **Hybrid GP/XMM/AVX2 `safecopy.rs`**: zero-loop overlapping GP/XMM for `0..=128 B`, overlapping 2x128B YMM for `129..=256 B`, and 128B AVX2 main loop with final overlapping tail
  * **64-way striped `Shadow::merging` locks** + non-straggler `wide_each` with recursion guard (`shadow.rs`)
  * **Zero-allocation `watch::writes_since`** (`Notes::any_since` / `Held::any_since`) + `SwitchToThread()` yield before `Sleep(1)` (`watch.rs`, `texture.rs`)
  * **Fast `RwLock` `PLACED_TEXTURES` lookup** (`resource.rs`)
  * **`O(K_due)` `TextureQueue` census**, TLS counter batching, lock-free `Hosted` TLS cache, and hoisted `State::tables` lookups (`descriptor/host.rs`, `draw.rs`, `port_cbv.rs`)
  * **AVX2 / BMI2 BCPack decoder**, `State::bound_heaps` cache, shadow refresh batching, and gathered `REMAPPED` notes (`s63k`)
* **Shader & GPU Pipeline:**
  * Uniformity & descriptor/raw-load reuse passes (`uniformity.rs`, `reuse.rs`)
  * Shader IR optimization passes (`opt.rs`, `paired.rs`: `EXT_FOLD`, `MEM_FWD`, `LICM`, `BARRIERS`, `FAST` — `VICTORY_SHADER_OPT=4031`) + `single_latches()` loop-latch normalization for clean vkd3d-proton DXIL lowering
  * Hardware VRS Tier 2 support (`vrs.rs`) and runtime-configurable rendering quality controls (`engine.rs`)

### Reference Benchmark Progression (1080p, 180s Settled Idle, Zero Errors)

Measured on our reference mid-range Linux system (**Ryzen 5 3600X 6C/12T + RX 6700 XT 12 GB ReBAR, Wine 11.23, Mesa RADV 26.3.1**, `0` panics / `0` device removals / `0` shader compiler crashes):

| Stage | Full 180s Avg (`ALL`) | Settled (`LAST_15`) | Settled Peak (`LAST_10`) | Frame Prep | HUD Readout |
| :--- | :---: | :---: | :---: | :---: | :---: |
| Baseline (`20261128n`) | `14.36 FPS` | `16.39 FPS` | `16.81 FPS` | `—` | `17 FPS` |
| `s61j` | `17.69 FPS` | `19.43 FPS` | `19.54 FPS` | `—` | `20 FPS` |
| `s62d` | `20.12 FPS` | `23.13 FPS` | `23.24 FPS` | `—` | `23–24 FPS` |
| `s63k` | `21.81 FPS` | `24.15 FPS` | `24.27 FPS` | `29.8 ms` | `25 FPS` |
| `s64c` | `21.47 FPS` | `24.98 FPS` | `25.19 FPS` | `27.8 ms` | `26 FPS` |
| **`s64f` (Current)** | **`25.29 FPS`** | **`26.60 FPS`** | **`26.83 FPS`** | **`26.7 ms`** | **`27 FPS (36.6 ms)`** |

---

## Quick Start

### Using a Prebuilt Release Zip
1. Download **`tuxs-victory-20261130-s64f-x86_64-v3.zip`** (works on **all Intel & AMD AVX2 CPUs**; AMD Zen 2+ users may optionally choose **`tuxs-victory-20261130-s64f-znver2.zip`**).
2. Extract `victory.exe` (and on Linux/Wine, keep the bundled `d3d12.dll`, `d3d12core.dll`, and `dxgi.dll` next to `victory.exe`; on native Windows, use Windows' own system D3D12 DLLs and only keep `victory.exe`).
3. Run from your local title directory:
   ```bash
   # Linux / Wine (with vkd3d-proton DLLs beside victory.exe):
   WINEDLLOVERRIDES="d3d12=n,dxgi=n" VKD3D_CONFIG=no_upload_hvv \
     VICTORY_THIN=1 VICTORY_ENHANCED_BARRIERS=1 VICTORY_PORT_CBV=1 \
     VICTORY_PORT_DESCRIPTORS=1 VICTORY_PORT_JOURNAL=1 VICTORY_SYNC_FINE=1 \
     VICTORY_WINE_PRIVATE_32BIT=1 VICTORY_SHADER_OPT=4031 \
     wine /path/to/victory.exe run --console series-x --execute /path/to/title.exe
   ```
   ```powershell
   # Windows 10/11 (native D3D12 — delete bundled vkd3d-proton DLLs if present):
   .\victory.exe run --console series-x --execute "D:\Path\To\title.exe"
   ```
   *(Optional: pre-compile shaders once with `victory.exe shaders /path/to/shaders.rpf` to eliminate live shader compilation stalls.)*

### Building From Source

Requires Rust (`rust-toolchain.toml` pins the tested toolchain) and either the MinGW-w64 cross-toolchain on Linux (`x86_64-pc-windows-gnu`) or MSVC Build Tools on Windows (`x86_64-pc-windows-msvc`).

```bash
# Portable AMD + Intel build (x86-64-v3, recommended for distribution):
RUSTFLAGS="-C target-cpu=x86-64-v3" cargo build --release --target x86_64-pc-windows-gnu -p victory

# AMD Zen 2–5 tuned build:
RUSTFLAGS="-C target-cpu=znver2" cargo build --release --target x86_64-pc-windows-gnu -p victory

# Native Windows build (MSVC):
cargo build --release -p victory
```

---

## Credits & Special Thanks

**Tux's-Victory** stands on the shoulders of an extraordinary open-source community. Huge thanks to every upstream project, fork, and contributor whose engineering, PRs, and ideas made this performance leap possible:

* **[Marvisak/VIctory](https://github.com/Marvisak/VIctory)** — Original upstream project, core D3D12.X translation layer, HLE runtime, loader, and DXIL shader recompiler.
* **[elaboratecl/VIctory-AMD-4K](https://github.com/elaboratecl/VIctory-AMD-4K)** — Stages 17–61 architectural foundation (`FreshTable`, `ListViews` L1D fast cache, TLS `CopyBatch`, zero-QI `KEEP_TLS`, `Rec` barrier coalescing, Enhanced Global Barriers, and in-game `F1` settings overlay).
* **[ToLIManl/VIctory-Hydra](https://github.com/ToLIManl/VIctory-Hydra)** — Shader IR optimizer (`opt.rs`, `paired.rs`), `single_latches()` loop normalization, Hardware VRS Tier 2, faster BCPack decode, runtime AVX2 `clzero_stub` (#15), hybrid `safecopy` (#14), 64-way striped `Shadow::merging` & zero-alloc `watch::writes_since` (#21), `PLACED_TEXTURES` fast path (#23), and runtime engine tuning controls.
* **VIctory-RDNA** — Shader `uniformity.rs` & `reuse.rs` optimization passes and Linux/RDNA tuning heritage.
* **VIctory-NVIDIA** — Kernel refusal cache (`#2834`), `part_runs` (`#2971`), and memory/copy-back refinements.
* **RAZDA4A-XEN** — `UPLOAD_POOL`, `Deferred::clear_keep_cap` / ref-order recycling, `Chunk.gpu` VA cache, `State::reset` warm container retention, O(1) 10-bit XMA VLC, `GUARDS` fast-skip, and `XMem map_same_skip`.
* **Community Contributors & PR Authors** — **fxceless** (`VICTORY_TABLE_STAGES` / `5d659e0`), **El1xr**, **klbf-lab**, **codec-d / cool_fox**, and everyone testing, profiling, and sharing telemetry across AMD, Intel, and NVIDIA rigs.
* **Ecosystem Dependencies** — **Wine**, **vkd3d-proton**, **Mesa (RADV / ANV)**, **LLVM**, **zlib-rs**, **opus-pure**, **blake3**, **memchr**, and **mimalloc**.
