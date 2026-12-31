#!/bin/sh
# Keep both files outside assets/ until reviewed.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
build_mac asase
mkdir -p target
out=$(mktemp -d target/surface-XXXXXXXX)
rustc --edition 2024 -O tools/gpu/relief.rs -o "$out/relief"
"$out/relief" "$out/surface.relief"
"$mac_bin/asase" --record-bake surface "$out/surface.relief"
echo "$out/surface.relief"
