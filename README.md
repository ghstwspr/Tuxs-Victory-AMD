# Tux's-Victory

**Tux's-Victory** is an Xbox Series X|S emulator and compatibility layer optimized for **Linux (Wine + vkd3d-proton + Mesa RADV)**, forked from [VIctory](https://github.com/Marvisak/VIctory) and the Belobug AMD renderer-porting tree.

Licensed under GPL-3.0-or-later (see [LICENSE](LICENSE)).

---

## Linux / RDNA 2 Benchmarks

Measured on **AMD Ryzen 5 3600X (6C/12T Zen 2) + Radeon RX 6700 XT (12 GB, ReBAR active)** running **Linux, Wine 11.23, vkd3d-proton 3.2.0, Mesa RADV 26.3.1** at **1080p** (`VICTORY_OUTPUT=1920x1080`, warm shader/pipeline cache, ray tracing off, 0 panics / 0 device removals):

| Stage | Settled FPS | Frame Time | Key Change |
|---|---:|---:|---|
| Baseline (warm 1080p, ReBAR) | 13.67 fps | 74.1 ms | Stock Wine / vkd3d-proton settings |
| + Fence & thread tuning | 15.00 fps | 66.7 ms | `VICTORY_WAIT_RESIDENT=0`, `VICTORY_THIN_THREADS=4` (eliminated ~140k fence waits & 500 ms spikes) |
| + ReBAR upload heap fix | 16.05 fps | 62.3 ms | `VKD3D_CONFIG=no_upload_hvv` (avoids PCIe BAR readbacks on CPU snapshot/diff heaps) |
| + Core CPU + Wine 32-bit private heap + Ports 2/5/7 | 16.98 fps | 58.9 ms | AVX2 `safecopy`, parallel snapshots, VRAM-backed `PORT_CBV`, `WINE_PRIVATE_32BIT=1`, `PORT_DESCRIPTORS=1`, `PORT_JOURNAL=1`, `SYNC_FINE=1` |
| + Uncap Linux RADV list pool | 17.45 fps | 57.3 ms | `VICTORY_IDLE_LISTS=512`, `VICTORY_LIST_CEILING=4096`, `VICTORY_SUBMIT_DEPTH=64` (eliminated 97 command lists recreated/frame) |
| + 6 thin threads | 18.07 fps | 55.4 ms | `VICTORY_THIN_THREADS=6` (submit wait `9.4 ms → 0.9 ms`) |
| + CBV `ListViews` cache + texture hash tuning | 18.12 fps | 55.2 ms | Cached Port #5 CBVs in `ListViews`, zero-`AddRef` `keep_ref`, `VICTORY_TEXTURE_HASH_EVERY=64` (-70% texture refresh CPU) |
| + Async SDMA upload queue + view-thread balance | **18.62 fps** | **53.7 ms** | `VICTORY_UP_QUEUE=1`, `VICTORY_VIEW_THREADS=3` (**19 fps** HUD, GPU **51% / 26.6 ms** active) |

---

## Key Linux / Wine / RADV Changes

### Code Optimizations
- **AVX2 128B/32B `victory_safe_copy` (`crates/victory-gpu/src/safecopy.rs`)**: Zen 2 CPUs lack `ERMS`/`FSRM`, causing `rep movsb` to run microcoded over 40+ MB/frame. Replaced with an AVX2 `vmovdqu` loop inside the existing fault-handler window.
- **Parallel AVX2 snapshots (`crates/victory-gpu/src/shadow.rs`, `host.rs`)**: Lowered `WIDE_JOB` from `1 MiB` → `256 KiB` so ~1 MiB per-submission snapshots fan out across workers using AVX2 `safecopy`.
- **Lock-free thread-local `wc::kind` cache (`crates/victory-gpu/src/wc.rs`)**: Epoch-guarded 16-slot thread-local cache + single-lookup `range_is_wc`.
- **Zero-alloc `watch::Notes::each` / `Held::range` (`crates/victory-gpu/src/watch.rs`)**: Removed per-call `Vec` allocations and added 1-page / 1-shard fast paths.
- **Shared `RwLock` + O(|written|) `copy_stale` (`crates/victory-gpu/src/shadow.rs`)**: Merged `copied`/`ranged` under one `RwLock`, added atomic `has_pending`, added a shared-read early exit when nothing is stale, and replaced full-buffer scans with an O(|written|) dirty-page loop when `ranged > 0`.
- **VRAM-backed Port #5 CBVs + `ListViews` cache + coalesced `defer_refresh` (`draw.rs`, `host.rs`, `descriptor/host.rs`)**:
  - Allows `VICTORY_PORT_CBV=1` to read constant buffers directly from their existing GDDR6 `Shadow` buffers via 16-byte-aligned raw SRV twins (`0` `card_steps` fills).
  - Caches Port #5 CBVs inside per-list `ListViews` using cached `(Shadow::gpu_base, Shadow::width)`, avoiding repeated `shadow::find` + COM `GetGPUVirtualAddress`/`GetDesc`/`Create*View` calls.
  - Added `HostHeap::keep_ref` to avoid redundant COM `AddRef`/`Release` pairs on cache hits.
  - Coalesced `HostList::defer_refresh` spans per shadow in place.
- **Wine private `VirtualAlloc + MEM_WRITE_WATCH` 32-bit heap (`VICTORY_WINE_PRIVATE_32BIT=1`, `xmem.rs`, `port.rs`)**:
  - Backs the 32-bit graphics heap with private `VirtualAlloc + MEM_WRITE_WATCH` instead of `MapViewOfFile` section views, replacing software `VirtualProtect` page guards with kernel `GetWriteWatch` (**-76%** write faults) while keeping hot GPU buffers in GDDR6 VRAM.
- **Single-pass `TextureQueue::all_due_and_census` (`descriptor/host.rs`)**: Halves `self.textures` mutex hold time during `heap_textures`.
- **Configurable guarded-texture blind-hash interval (`VICTORY_TEXTURE_HASH_EVERY`, `texture.rs`)**: Defaults to `8`; setting `64` cuts unchanged blind texture re-hashing 8× (`-70%` texture refresh CPU).
- **Wine `d3dcompiler_47` fix in `inplace::Rig::shade` (`inplace.rs`)**: Switched the probe compute shader to `RWStructuredBuffer<uint>` so the hardware userptr probe runs cleanly under Wine (`radv_probe_private_vs_mapview`).

### Important Linux / Wine / RADV Findings
- **Do NOT enable `VICTORY_PORT_CONSTANTS=1` on discrete GPUs**: Even when backed by private `VirtualAlloc` (which passes full zero-copy read + compute UAV write on RADV `amdgpu` userptr, whereas `MapViewOfFile` section views silently read zeros), keeping the 32-bit graphics heap in system RAM over PCIe triples GPU frame time (`~30 ms → ~100 ms`). Use `VICTORY_WINE_PRIVATE_32BIT=1` + VRAM-backed `VICTORY_PORT_CBV=1` instead.
- **Never combine `MEM_WRITE_WATCH` with `OpenExistingHeapFromAddress1` (userptr)**: Wine's `GetWriteWatch` resets dirty bits via `mprotect(PROT_READ)`, triggering `amdgpu` `mmu_notifier` invalidation stalls.
- **Do NOT use Windows `-Rdna2` list-pool clamps on Linux RADV**: Windows AMD drivers cap live command allocators around ~2,048 (`VICTORY_IDLE_LISTS=64`), which caused ~97 command lists/frame to be destroyed and recreated (`~23 ms/frame`). Linux RADV handles `VICTORY_IDLE_LISTS=512`, `VICTORY_LIST_CEILING=4096`, `VICTORY_SUBMIT_DEPTH=64` cleanly.
- **With ReBAR enabled, set `VKD3D_CONFIG=no_upload_hvv`**: Prevents D3D12 `UPLOAD` heaps from being placed in PCIe BAR memory where CPU snapshot/diff reads stall across PCIe.

---

## Quick Start (Linux)

### Requirements
- Rust toolchain with `x86_64-pc-windows-gnu` target (`rustup target add x86_64-pc-windows-gnu`) and `mingw-w64`
- Wine (11.23+ recommended) with vkd3d-proton (`d3d12.dll`, `d3d12core.dll`, `dxgi.dll` placed beside `victory.exe`) and Mesa RADV

### Build
```bash
./scripts/linux/build-tuxs-victory.sh
```

### Run
```bash
export APP_DIR="/path/to/app"
export WINEPREFIX="$HOME/.wine-tuxs-victory"
export VICTORY_EXE="/path/to/victory.exe"
./scripts/linux/play-tuxs-victory.sh
```

See [`scripts/linux/play-tuxs-victory.sh`](scripts/linux/play-tuxs-victory.sh) for all overridable `TUX_*` environment variables (`TUX_OUTPUT`, `TUX_THIN_THREADS`, `TUX_VIEW_THREADS`, `TUX_AMBIENT`, etc.).
