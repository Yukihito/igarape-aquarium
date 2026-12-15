#!/bin/sh
set -eu
cd "$(dirname "$0")"
build_dir=${CARGO_TARGET_DIR:-target}
name=Igarapé
if [ "${1:-}" = --lightweight ]; then
    name="Igarapé Light"
    shift
fi
destination=${1:-"$build_dir/release"}
bundle="$destination/$name.app"
cargo build --offline --locked --release --target-dir "$build_dir"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
install -m 755 "$build_dir/release/igarape" "$bundle/Contents/MacOS/igarape"
install -m 644 packaging/Info.plist "$bundle/Contents/Info.plist"
install -m 644 packaging/Igarape.icns "$bundle/Contents/Resources/Igarape.icns"
if [ "$name" = "Igarapé Light" ]; then
    info="$bundle/Contents/Info.plist"
    plutil -replace CFBundleIdentifier -string local.igarape.aquarium.light "$info"
    plutil -replace CFBundleName -string "$name" "$info"
    plutil -replace CFBundleDisplayName -string "$name" "$info"
    plutil -insert IgarapeLightweight -bool YES "$info"
fi
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
printf '%s\n' "$bundle"
