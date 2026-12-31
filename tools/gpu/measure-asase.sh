#!/bin/sh
# One fresh directory per experiment. Run both halves from the same checkout.
set -eu
cd "$(dirname "$0")/../.."
case "${1:-}" in
    mac|windows|collect) ;;
    *) echo "usage: $0 mac|windows|collect NAME [full|matched|film]" >&2; exit 2 ;;
esac
case "${2:-}" in
    ''|*[!A-Za-z0-9_-]*) echo 'Use a new alphanumeric experiment name' >&2; exit 2 ;;
esac
job=Asase7-$2
out=target/windows-link/$job
mkdir -p "$out"
mode=${3:-full}
case "$mode" in
    full|matched|film) ;;
    *) echo "use full, matched or film" >&2; exit 2 ;;
esac
scenes=$(python3 -I -S -B tools/gpu/asase-results.py --scenes)
tape() {
    if [ "$1" = film ]; then echo "$out/$platform-film-info/film.scene"; return; fi
    if [ -f "scenes/shore/$1.scene" ]; then echo "scenes/shore/$1.scene"
    else echo "scenes/shore-input/$1.scene"; fi
}
kind=matched
platform=$1
if [ "$mode" = film ]; then
    kind=film-info
    scenes=film
fi
cfg=$HOME/.ssh/igarape_config
pc=igarape-gpu
job="$job-$mode"
windows="$out/windows-$kind"
collect() {
    # A disconnected SFTP session must not leave a partial archive for analysis.
    [ "$(cat "$windows/job")" = "$job" ] || exit 1
    /usr/bin/sftp -F "$cfg" -b - "$pc" <<END
cd $job
get measurements.tar $windows/incoming.tar
END
    tar -tf "$windows/incoming.tar" > /dev/null
    mv "$windows/incoming.tar" "$windows/measurements.tar"
    tar -xf "$windows/measurements.tar" -C "$out"
}
if [ "$1" = collect ]; then
    collect
    exit
fi
mkdir "$out/$1-$kind"
if [ "$mode" = film ]; then
    python3 -I -S -B tools/gpu/asase-results.py --film-tape > "$(tape film)"
fi
git rev-parse HEAD > "$out/$1-$kind/revision"
git diff HEAD --binary | shasum -a 256 >> "$out/$1-$kind/revision"
git status --porcelain > "$out/$1-$kind/status"
if [ "$1" = mac ]; then
    cargo build --release --locked --offline --bin asase
    shasum -a 256 target/release/asase > "$out/mac-$kind/app.sha256"
    if [ "$mode" = film ]; then
        target/release/asase --observe "$(tape film)" "$out/mac-film"
        exit
    fi
    for n in 1 2 3; do
        for s in $scenes; do
            target/release/asase --observe "$(tape "$s")" "$out/mac$n-$s"
        done
    done
    exit
fi

tools/gpu/build-windows.sh asase
exe=target/x86_64-pc-windows-gnu/release/asase.exe
shasum -a 256 "$exe" > "$windows/app.sha256"
echo "$job" > "$windows/job"
# Avoid PowerShell's text conversion when redirecting the native counters.
# Wait for the end of each run before copying or archiving any captures.
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL WATER_LAYERS TEST_WINDOW FRAME_LOG GPU_STAGES SOAK_SECONDS; do
        echo "set IGARAPE_$key="
    done
    files=""
    if [ "$mode" = full ]; then
        echo 'set IGARAPE_TEST_WINDOW=1'
        echo 'set IGARAPE_FRAME_LOG=1'
        echo 'asase.exe > hidden.txt || exit /b 1'
        echo 'set IGARAPE_TEST_WINDOW='
        echo 'set IGARAPE_FRAME_LOG='
        echo 'set IGARAPE_SOAK_SECONDS=1800'
        echo 'asase.exe > long.csv || exit /b 1'
        echo 'set IGARAPE_SOAK_SECONDS='
        files="hidden.txt long.csv"
    fi
    if [ "$mode" = film ]; then
        echo 'asase.exe --observe film.scene win-film || exit /b 1'
        files=win-film
    else
        for n in 1 2 3; do
            for s in $scenes; do
                echo "echo Windows $n $s"
                echo "asase.exe --observe $s.scene win$n-$s || exit /b 1"
                files="$files win$n-$s"
            done
        done
    fi
    if [ "$mode" = full ]; then
        echo 'set IGARAPE_SOAK_SECONDS=110'
        echo 'set IGARAPE_GPU_STAGES=1'
        echo 'asase.exe > stages.csv || exit /b 1'
        files="$files stages.csv"
    fi
    echo "tar.exe -cf measurements.tar --exclude=win2-*/*.png --exclude=win3-*/*.png $files"
} | awk '{printf "%s\r\n", $0}' > "$windows/run.cmd"
{
    echo "mkdir $job"
    echo "cd $job"
    echo "put $exe"
    echo "put $windows/run.cmd"
    for s in $scenes; do echo "put $(tape "$s")"; done
} | /usr/bin/sftp -F "$cfg" -b - "$pc"
run_windows() {
    /usr/bin/ssh -T -F "$cfg" "$pc" "cd $job && run.cmd"
    collect
}
run_windows
