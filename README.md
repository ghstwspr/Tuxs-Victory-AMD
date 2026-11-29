# Tux's-Victory

**Tux's-Victory** is an Xbox Series X|S emulator and compatibility layer optimized for **Linux (Wine + vkd3d-proton + Mesa RADV)**, forked from [VIctory](https://github.com/Marvisak/VIctory) and the Belobug AMD renderer-porting tree.

Licensed under GPL-3.0-or-later (see [LICENSE](LICENSE)).

---

## Tested Hardware & Software Stack

All measurements below were captured on a single Linux desktop test bench at **1080p** (`VICTORY_OUTPUT=1920x1080`, warm shader/pipeline cache, ray tracing off, `0` panics / `0` device removals / `0` stalled pipelines):

| Component | Specification |
|---|---|
| **CPU** | AMD Ryzen 5 3600X (6C / 12T, Zen 2, 3.8–4.4 GHz) |
| **RAM** | 32 GB DDR4-3200 |
| **GPU** | AMD Radeon RX 6700 XT 12 GB GDDR6 (RDNA 2, **Resizable BAR / ReBAR enabled**) |
| **OS / Kernel** | Linux x86_64 |
| **Wine** | **System Wine 11.23** (includes upstream `views_tree` red-black tree fix) |
| **D3D12 Layer** | vkd3d-proton 3.2.0 (`VKD3D_CONFIG=no_upload_hvv`) |
| **Vulkan Driver** | Mesa RADV 26.3.1 (`RADV_PERFTEST=gpl`) |

> **Hardware Headroom Note:** On the RX 6700 XT at 1080p, measured GPU active wall time is **~26.6 ms/frame (~37.6 fps GPU ceiling, ~51% GPU busy)** with **~9.8–10.1 GiB VRAM** used (~2 GiB free headroom). Remaining frame time is 100% CPU-bound across `VICTORY_THIN` list translation and `victory-submit`.

---

## Linux / RDNA 2 Benchmarks

### Optimization Progression (1080p, System Wine 11.23, 180s Settled Runs)

| Stage | Settled `LAST_10` | Frame Time | Key Change |
|---|---:|---:|---|
| Baseline (warm 1080p, ReBAR) | 13.67 fps | 74.1 ms | Stock Wine / vkd3d-proton settings |
| + Fence & thread tuning | 15.00 fps | 66.7 ms | `VICTORY_WAIT_RESIDENT=0`, `VICTORY_THIN_THREADS=4` (eliminated ~140k fence waits & 500 ms spikes) |
| + ReBAR upload heap fix | 16.05 fps | 62.3 ms | `VKD3D_CONFIG=no_upload_hvv` (avoids PCIe BAR readbacks on CPU snapshot/diff heaps) |
| + Core CPU + Wine 32-bit private heap + Ports 2/5/7 | 16.98 fps | 58.9 ms | AVX2 `safecopy`, parallel snapshots, VRAM-backed `PORT_CBV`, `WINE_PRIVATE_32BIT=1`, `PORT_DESCRIPTORS=1`, `PORT_JOURNAL=1`, `SYNC_FINE=1` |
| + Uncap Linux RADV list pool | 17.45 fps | 57.3 ms | `VICTORY_IDLE_LISTS=512`, `VICTORY_LIST_CEILING=4096`, `VICTORY_SUBMIT_DEPTH=64` (eliminated 97 command lists recreated/frame) |
| + 6 thin threads | 18.07 fps | 55.4 ms | `VICTORY_THIN_THREADS=6` (submit wait `9.4 ms → 0.9 ms`) |
| + CBV `ListViews` cache + texture hash tuning | 18.12 fps | 55.2 ms | Cached Port #5 CBVs in `ListViews`, zero-`AddRef` `keep_ref`, `VICTORY_TEXTURE_HASH_EVERY=64` (-70% texture refresh CPU) |
| + Async SDMA upload queue + view-thread balance | 18.62 fps | 53.7 ms | `VICTORY_UP_QUEUE=1`, `VICTORY_VIEW_THREADS=3` (**19 fps** HUD, GPU **51% / 26.6 ms** active) |
| + `KEEP_AHEAD` + `HOLES_ONCE` + Wine hooks + `mimalloc` | **18.68 fps** | **53.6 ms** | `VICTORY_KEEP_AHEAD=1`, `VICTORY_HOLES_ONCE=30`, `ucrtbase` `port_descriptors` hooks, `mimalloc` allocator |
| **v2 Production** (+ indoor ambient floor + shader priority) | **18.62 fps** (`LAST_15` **18.27**) | **53.8 ms** | `VICTORY_AMBIENT_FLOOR=0.22` + bloom cap + violet scrub (**5.5×** brighter dark interiors), `VICTORY_PIPELINE_LOWEST=0` (`0` stalled pipelines), `14,003` VRAM CBVs/f, `1.0 MB` copy-back |

### Wine Runtime Comparison (Exact Same Binary, 1080p)

| Wine Runtime | Settled `LAST_10` | Frame Time | `prep` | Notes |
|---|---:|---:|---:|---|
| **System Wine 11.23** (built-in `views_tree` rb-tree) | **18.68 fps** | **53.6 ms** | ~34 ms | **2.76× faster — strongly recommended** |
| Wine 11.0 Staging / GE-Proton 11-14 (no `views_tree`) | 6.77 fps | 154.2 ms | 120.2 ms | O(N) `wineserver` view scans burn ~85 ms/frame |

---

## Key Linux / Wine / RADV Changes

### Code Optimizations
- **AVX2 128B/32B `victory_safe_copy` (`crates/victory-gpu/src/safecopy.rs`)**: Zen 2 CPUs lack `ERMS`/`FSRM`, causing `rep movsb` to run microcoded over 40+ MB/frame. Replaced with an AVX2 `vmovdqu` loop inside the existing fault-handler window.
- **Parallel AVX2 snapshots (`crates/victory-gpu/src/shadow.rs`, `host.rs`)**: Lowered `WIDE_JOB` from `1 MiB` → `256 KiB` so ~1 MiB per-submission snapshots fan out across workers using AVX2 `safecopy`.
- **`mimalloc` global allocator (`Cargo.toml`, `copystat.rs`)**: Enabled by default on the front end for lower multi-threaded allocation contention across `VICTORY_THIN` and descriptor workers.
- **Range-retained ahead refreshes (`VICTORY_KEEP_AHEAD=1`, `host.rs`)**: Keeps `refresh_front`/`refresh_ahead` entries across unrelated writes, slashing copy-back and upload bandwidth.
- **Cached virtual-memory hole census (`VICTORY_HOLES_ONCE=30`, `watch.rs`)**: Reuses hole-census answers for up to 30 checks (invalidated immediately on map/unmap/commit) and notes placeholder reservations (`VICTORY_NOTED_PLACEHOLDERS=1`) for Wine where `MemoryRegionInformationEx` is unsupported.
- **Extended Wine `port_descriptors` hooks (`port_descriptors.rs`, `kernel.rs`)**: Wraps `memcpy_s`, `memmove_s`, `RtlCopyMemory`, and `RtlMoveMemory` plus dynamic `GetProcAddress` lookups, eliminating Wine descriptor fallback misses.
- **Lock-free thread-local `wc::kind` cache (`crates/victory-gpu/src/wc.rs`)**: Epoch-guarded 16-slot thread-local cache + single-lookup `range_is_wc`, keeping write-combined shader writes in VRAM (`VICTORY_WC_NO_BACK=1`, copy-back `~45 MB → 1.0 MB/frame`).
- **Zero-alloc `watch::Notes::each` / `Held::range` (`crates/victory-gpu/src/watch.rs`)**: Removed per-call `Vec` allocations and added 1-page / 1-shard fast paths.
- **Shared `RwLock` + O(|written|) `copy_stale` (`crates/victory-gpu/src/shadow.rs`)**: Merged `copied`/`ranged` under one `RwLock`, added atomic `has_pending`, added a shared-read early exit when nothing is stale, and replaced full-buffer scans with an O(|written|) dirty-page loop when `ranged > 0`.
- **VRAM-backed Port #5 CBVs + `ListViews` cache + coalesced `defer_refresh` (`draw.rs`, `host.rs`, `descriptor/host.rs`)**:
  - Allows `VICTORY_PORT_CBV=1` to read constant buffers directly from their existing GDDR6 `Shadow` buffers via 16-byte-aligned raw SRV twins (`~14,000` CBVs/frame, `0` `card_steps` fills).
  - Caches Port #5 CBVs inside per-list `ListViews` using cached `(Shadow::gpu_base, Shadow::width)`, avoiding repeated `shadow::find` + COM `GetGPUVirtualAddress`/`GetDesc`/`Create*View` calls.
  - Added `HostHeap::keep_ref` to avoid redundant COM `AddRef`/`Release` pairs on cache hits.
  - Coalesced `HostList::defer_refresh` spans per shadow in place.
- **Wine private `VirtualAlloc + MEM_WRITE_WATCH` 32-bit heap (`VICTORY_WINE_PRIVATE_32BIT=1`, `xmem.rs`, `port.rs`)**:
  - Backs the 32-bit graphics heap with private `VirtualAlloc + MEM_WRITE_WATCH` instead of `MapViewOfFile` section views, replacing software `VirtualProtect` page guards with kernel `GetWriteWatch` (**-76%** write faults) while keeping hot GPU buffers in GDDR6 VRAM.
- **Indoor indirect-lighting floor + bloom compression (`VICTORY_AMBIENT_FLOOR`, `ambient.rs`)**:
  - Adds a depth-creased ambient floor (default `0.22` in the Linux launcher) that lifts dark interiors **5.5×** without washing out sunlit scenes, caps bright-window radiance feedback (`luma <= 3.0`), and filters magenta/violet uninitialized probe artifacts on AMD.
- **Wine pipeline compiler guard & 64 MiB worker stacks (`pipeline/make.rs`, `pipeline/known.rs`)**:
  - Prevents Wine `vkd3d-proton` stack overflows (`0xc00000fd`) from killing pipeline workers, quarantines crashing pipelines in `warm-bad.txt`, and honors `VICTORY_PIPELINE_LOWEST=0` so 6-core CPUs don't starve shader compilation.
- **Single-pass `TextureQueue::all_due_and_census` (`descriptor/host.rs`)** & **configurable `VICTORY_TEXTURE_HASH_EVERY` (`texture.rs`)**:
  - Halves `self.textures` mutex hold time and sets blind-hash cadence to `64` (**-70%** texture refresh CPU).
- **Wine `d3dcompiler_47` compatibility (`rootstring.rs`, `inplace.rs`, `host.rs`, `indirect.rs`, `ambient.rs`)**:
  - Serializes root signatures directly from `#define RS` strings (`rootstring::make`) and avoids HLSL features unsupported by Wine's builtin compiler.

### Important Linux / Wine / RADV Findings
- **Use Wine 11.23+ (with `views_tree` rb-tree):** Older Wine / Proton builds without `views_tree` (e.g. Wine 11.0 Staging) run **2.76× slower** (`6.77 fps` vs `18.68 fps`) due to O(N) `wineserver` address-space scans.
- **Do NOT enable `VICTORY_PORT_CONSTANTS=1` on discrete GPUs:** Even when backed by private `VirtualAlloc` (which passes full zero-copy read + compute UAV write on RADV `amdgpu` userptr, whereas `MapViewOfFile` section views silently read zeros), keeping the 32-bit graphics heap in system RAM over PCIe triples GPU frame time (`~30 ms → ~100 ms`). Use `VICTORY_WINE_PRIVATE_32BIT=1` + VRAM-backed `VICTORY_PORT_CBV=1` instead.
- **Never combine `MEM_WRITE_WATCH` with `OpenExistingHeapFromAddress1` (userptr):** Wine's `GetWriteWatch` resets dirty bits via `mprotect(PROT_READ)`, triggering `amdgpu` `mmu_notifier` invalidation stalls.
- **Do NOT use Windows `-Rdna2` list-pool clamps on Linux RADV:** Windows AMD drivers cap live command allocators around ~2,048 (`VICTORY_IDLE_LISTS=64`), which caused ~97 command lists/frame to be destroyed and recreated (`~23 ms/frame`). Linux RADV handles `VICTORY_IDLE_LISTS=512`, `VICTORY_LIST_CEILING=4096`, `VICTORY_SUBMIT_DEPTH=64` cleanly.
- **With ReBAR enabled, set `VKD3D_CONFIG=no_upload_hvv`:** Prevents D3D12 `UPLOAD` heaps from being placed in PCIe BAR memory where CPU snapshot/diff reads stall across PCIe.

---

## Quick Start (Linux)

### Requirements
- Rust toolchain with `x86_64-pc-windows-gnu` target (`rustup target add x86_64-pc-windows-gnu`) and `mingw-w64`
- **Wine 11.23+** (built-in `views_tree` rb-tree) with **vkd3d-proton** (`d3d12.dll`, `d3d12core.dll`, `dxgi.dll` placed beside `victory.exe`) and **Mesa RADV**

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

See [`scripts/linux/play-tuxs-victory.sh`](scripts/linux/play-tuxs-victory.sh) for all overridable `TUX_*` environment variables (`TUX_OUTPUT`, `TUX_THIN_THREADS`, `TUX_VIEW_THREADS`, `TUX_AMBIENT`, `TUX_AMBIENT_FLOOR`, `TUX_PIPELINE_LOWEST`, `TUX_HUD`, etc.).
