#!/bin/sh
# Replay longer than the benchmark, including the calm after the first gust.
set -eu
cd "$(dirname "$0")/../.."
. tools/gpu/windows-job.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) exit 2 ;; esac
prepare_windows_job "Mirror-$1" 4096
out="target/windows-link/Mirror-$1"
test -s "$out/revision.txt"
{
    awk '/^asase /{$5=756} {print}' "$out/clip.scene"
    for n in 540 600 660 720 779; do echo "$n mark"; done
} > "$out/long.scene"
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL WATER_LAYERS PASS_TRACE MIRROR_1080 MIRROR_1620 MIRROR_2160; do
        echo "set IGARAPE_$key="
    done
    echo 'set IGARAPE_GPU_STAGES=1'
    echo 'set IGARAPE_MIRROR_CLIP=1'
    for h in 1080 1620 2160; do
        echo "echo long-$h"
        echo "set IGARAPE_MIRROR_$h=1"
        echo "asase.exe --observe long.scene rlong-$h > rlong-$h.csv || exit /b 1"
        echo "set IGARAPE_MIRROR_$h="
    done
} | awk '{printf "%s\r\n", $0}' > "$out/long.cmd"
cfg=$HOME/.ssh/igarape_config
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
cd $job_sftp
mkdir extended
cd extended
put $out/long.scene
put $out/long.cmd
put $out/asase.exe
END
/usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd\\extended && long.cmd"
