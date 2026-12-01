#!/usr/bin/env bash
# Cross-compile Tux's-Victory (Windows x86_64 binary for Wine + vkd3d-proton) on Linux.
#
# Requirements:
#   - rustup target add x86_64-pc-windows-gnu
#   - x86_64-w64-mingw32-gcc (mingw-w64)
#
# Environment overrides:
#   TUX_TARGET_CPU : Rust -C target-cpu (default: x86-64-v3; use znver2/znver3/znver4/native for your host)
#   TUX_PROFILE    : release (default) or diag
#   TUX_FEATURES   : cargo features (default: keys; add diagnostics for diag profile)
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
CPU="${TUX_TARGET_CPU:-x86-64-v3}"
PROFILE="${TUX_PROFILE:-release}"
FEATURES="${TUX_FEATURES:-keys}"

cd "$ROOT"

echo "[tuxs-victory] Building bin=victory profile=${PROFILE} features=${FEATURES} target-cpu=${CPU}"
if [[ "$PROFILE" == "release" ]]; then
  RUSTFLAGS="-C target-cpu=${CPU} -C lto=thin" cargo build \
    --release \
    --features "${FEATURES}" \
    --target x86_64-pc-windows-gnu \
    --bin victory
  OUT="target/x86_64-pc-windows-gnu/release/victory.exe"
else
  RUSTFLAGS="-C target-cpu=${CPU} -C lto=thin" cargo build \
    --profile "${PROFILE}" \
    --features "${FEATURES}" \
    --target x86_64-pc-windows-gnu \
    --bin victory
  OUT="target/x86_64-pc-windows-gnu/${PROFILE}/victory.exe"
fi

echo "[tuxs-victory] Built: ${ROOT}/${OUT}"
ls -lh "${ROOT}/${OUT}"
