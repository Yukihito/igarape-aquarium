#!/bin/sh
# Keep both files outside assets/ until reviewed.
set -eu
cd "$(dirname "$0")/../.."
cargo build --locked --offline --release --bin asase
out=$(mktemp -d target/surface-XXXXXXXX)
rustc --edition 2024 -O tools/gpu/relief.rs -o "$out/relief"
"$out/relief" "$out/surface.relief"
target/release/asase --record-bake surface "$out/surface.relief"
echo "$out/surface.relief"
