#!/bin/sh
# Compile the embedded sources against the renderer's real pipeline descriptions.
set -eu
cd "$(dirname "$0")/../.."
case "${1:-both}" in
    mac|windows|both) ;;
    *) echo "usage: $0 [mac|windows|both]" >&2; exit 2 ;;
esac
mkdir -p target/windows-link
out=$(mktemp -d target/windows-link/shaders-XXXXXXXX)
echo "Logs: $out"
if [ "${1:-both}" != windows ]; then
    cargo build --release --locked --offline --bin asase --bin specimen
    for app in asase specimen; do
        target/release/$app --check-shaders > "$out/mac-$app.csv"
        cat "$out/mac-$app.csv"
    done
fi
if [ "${1:-both}" != mac ]; then
    for app in asase specimen; do tools/gpu/build-windows.sh "$app"; done
    cfg=$HOME/.ssh/igarape_config
    job=${out##*/}
    /usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job
cd $job
put target/x86_64-pc-windows-gnu/release/asase.exe
put target/x86_64-pc-windows-gnu/release/specimen.exe
END
    for app in asase specimen; do
        /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd $job && $app.exe --check-shaders" > "$out/win-$app.csv"
        grep -q "^OK,$app" "$out/win-$app.csv"
        cat "$out/win-$app.csv"
    done
fi
