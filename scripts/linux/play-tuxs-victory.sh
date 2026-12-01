#!/usr/bin/env bash
# Tux's-Victory — Linux / Wine + vkd3d-proton + RADV launcher.
#
# Required environment variables:
#   APP_DIR      : Target application root directory
#   VICTORY_EXE  : Path to victory.exe (same directory should contain vkd3d-proton d3d12.dll, d3d12core.dll, dxgi.dll)
#
# Optional environment variables:
#   WINEPREFIX          : Wine prefix path (default: $HOME/.wine-tuxs-victory)
#   WINE_BIN            : Wine binary (default: wine)
#   TUX_OUTPUT          : Output resolution (default: 1920x1080)
#   TUX_CONSOLE         : series-x (default) or series-s
#   TUX_THIN_THREADS    : List-translation worker threads (default: 6 on 6C/12T; adjust to your core count)
#   TUX_VIEW_THREADS    : Descriptor sync threads (default: 3)
#   TUX_AMBIENT         : Indirect-lighting stand-in multiplier (default: 1; e.g. 1.5 for brighter interiors)
#   TUX_HUD             : 1 to enable MangoHud if installed (default: 0)
#   TUX_FG              : 1 to enable AMD FidelityFX FSR 3.1 Upscaler + FSR 3 Frame Generation (default: 0 / OFF)
#   VKD3D_CONFIG        : Defaults to no_upload_hvv (recommended with ReBAR)
set -euo pipefail
ulimit -c 0

: "${APP_DIR:?Set APP_DIR to your target application directory}"
: "${VICTORY_EXE:?Set VICTORY_EXE to your built victory.exe path}"

export WINEPREFIX="${WINEPREFIX:-$HOME/.wine-tuxs-victory}"
WINE_BIN="${WINE_BIN:-wine}"

# Wine / vkd3d-proton settings
export WINEDLLOVERRIDES="${WINEDLLOVERRIDES:-d3d12,d3d12core,dxgi=n,b}"
export VKD3D_CONFIG="${VKD3D_CONFIG:-no_upload_hvv}"
export VKD3D_FEATURE_LEVEL="${VKD3D_FEATURE_LEVEL:-12_2}"
export RADV_PERFTEST="${RADV_PERFTEST:-gpl}"

# Tux's-Victory verified Linux / RDNA 2 defaults
export VICTORY_RELAY_SET=2
export VICTORY_CARD_STEPS_SET=2
export VICTORY_PIPELINE_WAIT_AGAIN_MS=0
export VICTORY_PIPELINE_LOWEST="${TUX_PIPELINE_LOWEST:-0}"
export VICTORY_LATE_WAIT_LISTS="${TUX_LATE_WAIT_LISTS:-256}"
export VICTORY_SUBMIT_FRAMES=2
export VICTORY_SUBMIT_DEPTH="${TUX_SUBMIT_DEPTH:-64}"
export VICTORY_IDLE_LISTS="${TUX_IDLE_LISTS:-512}"
export VICTORY_LIST_CEILING="${TUX_LIST_CEILING:-4096}"
export VICTORY_CARD_STEPS_POOL=8
export VICTORY_BURY_LAG=16
export VICTORY_FALLBACK_HEAPS=1
export VICTORY_RESIDENCY=1
export VICTORY_TEXTURE_BUDGET_MB="${TUX_TEXTURE_BUDGET_MB:-6144}"
export VICTORY_CARD_BUFFERS_MIN_MB="${TUX_CARD_BUFFERS_MIN_MB:-1}"
export VICTORY_CARD_BUFFERS_MB="${TUX_CARD_BUFFERS_MB:-1024}"
export VICTORY_CARD_AWAKE=0
export VICTORY_AMBIENT="${TUX_AMBIENT:-1}"
export VICTORY_AMBIENT_FLOOR="${TUX_AMBIENT_FLOOR:-0.22}"
export VICTORY_LANE_CORE=1
export VICTORY_PORT_GUARD=1
export VICTORY_STORE_BESIDE=1

# Linux / Wine wins:
#   - VICTORY_WINE_PRIVATE_32BIT=1 : private VirtualAlloc + MEM_WRITE_WATCH 32-bit heap (-76% VirtualProtect faults)
#   - VICTORY_PORT_CBV=1           : VRAM-backed constant buffers via 16B raw SRV twins + ListViews cache
#   - VICTORY_PORT_DESCRIPTORS=1   : store-patched descriptor tracking + Wine memcpy_s/RtlCopyMemory hooks
#   - VICTORY_PORT_JOURNAL=1       : fine-grained write-watch journal + async heap sync
#   - VICTORY_SYNC_FINE=1          : per-slot descriptor sync
#   - VICTORY_UP_QUEUE=1           : async SDMA copy queue for buffer uploads
#   - VICTORY_KEEP_AHEAD=1         : retain ahead buffer refreshes across unrelated writes
#   - VICTORY_TEXTURE_HASH_EVERY=64: 8x less blind texture re-hashing on guarded views
#   - VICTORY_WC_NO_BACK=1         : keep write-combined shader writes in VRAM
#   - VICTORY_WAIT_RESIDENT=0      : skip per-allocation synchronous GPU fence waits
#   - VICTORY_PIPELINE_LOWEST=0    : avoid starving shader compiler workers on 6-core CPUs
export VICTORY_WINE_PRIVATE_32BIT="${TUX_WINE_PRIVATE_32BIT:-1}"
export VICTORY_PORT_CBV="${TUX_PORT_CBV:-1}"
export VICTORY_PORT_DESCRIPTORS="${TUX_PORT_DESCRIPTORS:-1}"
export VICTORY_PORT_JOURNAL="${TUX_PORT_JOURNAL:-1}"
export VICTORY_SYNC_FINE="${TUX_SYNC_FINE:-1}"
export VICTORY_UP_QUEUE="${TUX_UP_QUEUE:-1}"
export VICTORY_KEEP_AHEAD="${TUX_KEEP_AHEAD:-1}"
export VICTORY_TEXTURE_HASH_EVERY="${TUX_TEXTURE_HASH_EVERY:-64}"
export VICTORY_WC_NO_BACK="${TUX_WC_NO_BACK:-1}"
export VICTORY_WAIT_RESIDENT="${TUX_WAIT_RESIDENT:-0}"
export VICTORY_THIN_THREADS="${TUX_THIN_THREADS:-4}"
export VICTORY_VIEW_THREADS="${TUX_VIEW_THREADS:-2}"
export VICTORY_ENHANCED_BARRIERS="${TUX_ENHANCED_BARRIERS:-1}"
export VICTORY_SHADER_OPT="${TUX_SHADER_OPT:-4031}"
export VICTORY_OUTPUT="${TUX_OUTPUT:-1920x1080}"

if [[ "${TUX_FG:-0}" == "1" ]]; then
  export VICTORY_FIDELITYFX_FRAMEGEN=1
  export VICTORY_FSR_VERSION="${TUX_FSR_VERSION:-3}"
  export VICTORY_FFX_SCALE="${TUX_FFX_SCALE:-0.667}"
  export VICTORY_FG_VSYNC="${TUX_FG_VSYNC:-1}"
fi

CMD=("$WINE_BIN" "$VICTORY_EXE" --console "${TUX_CONSOLE:-series-x}" "$APP_DIR" "$@")
if [[ "${TUX_HUD:-0}" == "1" ]] && command -v mangohud >/dev/null 2>&1; then
  CMD=(mangohud "${CMD[@]}")
fi

exec "${CMD[@]}"
