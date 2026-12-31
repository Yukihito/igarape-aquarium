#!/bin/sh
set -eu
cd "$(dirname "$0")"
. tools/build.sh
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
case ${1:-} in -*) echo "Unknown option: $1" >&2; exit 2 ;; esac
[ "$#" -le 1 ] || { echo "usage: $0 [--asase|--specimen|--lightweight] [destination]" >&2; exit 2; }
destination=${1:-"$mac_bin"}
bundle="$destination/$name.app"
build_mac "$binary"
mkdir -p "$bundle/Contents/MacOS" "$bundle/Contents/Resources"
install -m 755 "$mac_bin/$binary" "$bundle/Contents/MacOS/$binary"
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
