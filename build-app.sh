#!/bin/sh
set -eu
cd "$(dirname "$0")"
build_dir=${CARGO_TARGET_DIR:-target}
name=Igarapé
binary=igarape
if [ "${1:-}" = --lightweight ]; then
    name="Igarapé Light"
    shift
elif [ "${1:-}" = --asase ]; then
    name=浅瀬
    binary=asase
    shift
elif [ "${1:-}" = --specimen ]; then
    name=標本室
    binary=specimen
    shift
fi
destination=${1:-"$build_dir/release"}
bundle="$destination/$name.app"
cargo build --offline --locked --release --bin "$binary" --target-dir "$build_dir"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
install -m 755 "$build_dir/release/$binary" "$bundle/Contents/MacOS/$binary"
install -m 644 packaging/Info.plist "$bundle/Contents/Info.plist"
install -m 644 packaging/Igarape.icns "$bundle/Contents/Resources/Igarape.icns"
info="$bundle/Contents/Info.plist"
if [ "$name" != "Igarapé" ]; then
    plutil -replace CFBundleName -string "$name" "$info"
    plutil -replace CFBundleDisplayName -string "$name" "$info"
fi
if [ "$binary" != igarape ]; then
    plutil -replace CFBundleIdentifier -string "local.igarape.$binary" "$info"
    plutil -replace CFBundleExecutable -string "$binary" "$info"
elif [ "$name" = "Igarapé Light" ]; then
    plutil -replace CFBundleIdentifier -string local.igarape.aquarium.light "$info"
    plutil -insert IgarapeLightweight -bool YES "$info"
fi
codesign --force --sign - "$bundle"
codesign --verify --strict "$bundle"
printf '%s\n' "$bundle"
