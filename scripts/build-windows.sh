#!/usr/bin/env bash
# Cross-compile JW Multimedia for Windows x64 (NSIS installer + portable exe)
# from Linux. See docs/BUILD-WINDOWS.md for the one-time toolchain setup.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
VERSION="$(python3 -c "import json;print(json.load(open('$ROOT/src-tauri/tauri.conf.json'))['version'])")"

# Tool locations used on this machine. Override with LLVM_BIN / NSIS_BIN.
LLVM_BIN="${LLVM_BIN:-$HOME/.local/opt/llvm-cross/usr/bin}"
LLVM_LIB="${LLVM_LIB:-$HOME/.local/opt/llvm-cross/usr/lib64:$HOME/.local/opt/llvm-cross/usr/lib}"
NSIS_BIN="${NSIS_BIN:-$HOME/.local/opt/nsis/usr/bin}"
NSIS_DATA="${NSISDIR:-$HOME/.local/opt/nsis/usr/share/nsis}"

[ -x "$LLVM_BIN/clang-cl" ] || { echo "Falta clang-cl en $LLVM_BIN"; exit 1; }
[ -x "$NSIS_BIN/makensis" ] || { echo "Falta makensis en $NSIS_BIN"; exit 1; }

export PATH="$NSIS_BIN:$LLVM_BIN:$PATH"
export LD_LIBRARY_PATH="$LLVM_LIB${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
export NSISDIR="$NSIS_DATA"
# Keep memory use low: a parallel Windows build can exhaust RAM on 16 GB.
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-1}"

# cargo-xwin's bundled MSVC CRT lacks stdalign.h (needed by ring).
UCRT="$HOME/.cache/cargo-xwin/xwin/sdk/include/ucrt"
if [ -d "$UCRT" ] && [ ! -f "$UCRT/stdalign.h" ]; then
  cat > "$UCRT/stdalign.h" <<'EOF'
#pragma once
#ifndef _STDALIGN
#define _STDALIGN
#if !defined __cplusplus
#define alignas _Alignas
#define alignof _Alignof
#endif
#define __alignas_is_defined 1
#define __alignof_is_defined 1
#endif
EOF
fi

cd "$ROOT"
npx --yes @tauri-apps/cli@2.13.0 build \
  --runner cargo-xwin \
  --target x86_64-pc-windows-msvc \
  --bundles nsis

mkdir -p dist
cp -f "src-tauri/target/x86_64-pc-windows-msvc/release/bundle/nsis/JW Multimedia +_${VERSION}_x64-setup.exe" \
  "dist/JW-Multimedia-Plus-${VERSION}-windows-x64-setup.exe"
cp -f "src-tauri/target/x86_64-pc-windows-msvc/release/jwmultimedia.exe" \
  "dist/JW-Multimedia-Plus-${VERSION}-windows-x64-portable.exe"

echo
echo "Listo:"
ls -lh dist/*windows*
