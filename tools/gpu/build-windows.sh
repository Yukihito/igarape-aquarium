#!/bin/bash
# Build on the Mac. Neither Zig nor a development kit is needed on the PC.
set -eu
cd "$(dirname "$0")/../.."
. tools/gpu/windows-env.sh
"$ZIG" version
case "${1:-specimen}" in
    asase|specimen) app=${1:-specimen} ;;
    *) echo "usage: $0 [specimen|asase]" >&2; exit 2 ;;
esac
cargo build --release --locked --offline --target x86_64-pc-windows-gnu --bin "$app"
