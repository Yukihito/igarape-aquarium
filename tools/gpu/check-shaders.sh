#!/bin/sh
# Compile the embedded sources against the renderer's real pipeline descriptions.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
case "${1:-both}" in
    mac|windows|both) ;;
    *) echo "usage: $0 [mac|windows|both]" >&2; exit 2 ;;
esac
case ${2:-} in ""|--runtime) ;; *) exit 2 ;; esac
[ "$#" -le 2 ] || exit 2
mkdir -p target/windows-link
out=$(mktemp -d target/windows-link/shaders-XXXXXXXX)
echo "Logs: $out"
if [ "${1:-both}" != windows ]; then
    build_mac asase,specimen
    for app in asase specimen; do
        "$mac_bin/$app" --check-shaders > "$out/mac-$app.csv"
        cat "$out/mac-$app.csv"
        if [ "${2:-}" = --runtime ]; then
            IGARAPE_TEST_LIFETIMES=1 "$mac_bin/$app" > "$out/mac-$app.log"
            grep '^lifetimes,Metal,.*OK' "$out/mac-$app.log"
        fi
    done
fi
if [ "${1:-both}" != mac ]; then
    build_windows asase,specimen
    cp "$win_bin/asase.exe" "$win_bin/specimen.exe" "$out/"
    cfg=$HOME/.ssh/igarape_config
    job=${out##*/}
    prepare_windows_job "$job" 256
    /usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job_sftp
cd $job_sftp
put $out/asase.exe
put $out/specimen.exe
END
    for app in asase specimen; do
        /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && $app.exe --check-shaders" > "$out/win-$app.csv"
        grep -q "^OK,$app" "$out/win-$app.csv"
        cat "$out/win-$app.csv"
        if [ "${2:-}" = --runtime ]; then
            /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && set IGARAPE_TEST_LIFETIMES=1&& $app.exe && set IGARAPE_TEST_LIFETIMES=&& set IGARAPE_TEST_WINDOW=1&& $app.exe" > "$out/win-$app.log"
            grep '^lifetimes,D3D12,.*OK' "$out/win-$app.log"
            grep '^Win32 .*OK' "$out/win-$app.log"
        fi
    done
fi
