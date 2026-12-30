#!/bin/bash
# Build on the Mac. Neither Zig nor a development kit is needed on the PC.
set -eu
cd "$(dirname "$0")/../.."
export ZIG="${ZIG:-$PWD/target/windows-link/stage6/zig-aarch64-macos-0.15.2/zig}"
export ZIG_GLOBAL_CACHE_DIR="$PWD/target/zig-cache"
export ZIG_LOCAL_CACHE_DIR="$PWD/target/zig-local"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="$PWD/tools/gpu/link-windows.sh"
"$ZIG" version
case "${1:-specimen}" in
    asase|specimen) app=${1:-specimen} ;;
    *) echo "usage: $0 [specimen|asase]" >&2; exit 2 ;;
esac
cargo build --release --locked --offline --target x86_64-pc-windows-gnu --bin "$app"
