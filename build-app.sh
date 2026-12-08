#!/bin/sh
set -eu
cd "$(dirname "$0")"
build_dir=${CARGO_TARGET_DIR:-target}
destination=${1:-"$build_dir/release"}
bundle="$destination/Igarapé.app"
cargo build --offline --locked --release --target-dir "$build_dir"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
install -m 755 "$build_dir/release/igarape" "$bundle/Contents/MacOS/igarape"
install -m 644 packaging/Info.plist "$bundle/Contents/Info.plist"
install -m 644 packaging/Igarape.icns "$bundle/Contents/Resources/Igarape.icns"
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
printf '%s\n' "$bundle"
