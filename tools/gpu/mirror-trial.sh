#!/bin/sh
# Use the same binary and wind tape throughout. Keep image readbacks out
# of the measured interval (the only required mark is during warmup).
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) echo "usage: $0 NAME" >&2; exit 2 ;; esac
job="Mirror-$1"
out="target/windows-link/$job"
prepare_windows_job "$job" 4096
build_windows asase
mkdir -p target/windows-link
mkdir "$out"
cp "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" >> "$out/revision.txt"
tape=scenes/shore-input/wind.scene
awk '$2!="mark" || $1==20' "$tape" > "$out/timing.scene"
awk '$2!="mark" || $1==20 || $1==144 || $1==251 || $1==260 || $1==335 || $1==479' "$tape" > "$out/clip.scene"
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL WATER_LAYERS PASS_TRACE MIRROR_CLIP MIRROR_1080 MIRROR_1620 MIRROR_2160; do
        echo "set IGARAPE_$key="
    done
    echo 'set IGARAPE_GPU_STAGES=1'
    # Each scale runs once in each position.
    for row in '1 1080 1620 2160' '2 1620 2160 1080' '3 2160 1080 1620' 'clip 1080 1620 2160'; do
        set -- $row
        trial=$1
        shift
        scene=timing
        if [ "$trial" = clip ]; then
            scene=clip
            echo 'set IGARAPE_MIRROR_CLIP=1'
        fi
        for h do
            id="r$trial-$h"
            echo "echo $id"
            echo "set IGARAPE_MIRROR_$h=1"
            echo "asase.exe --observe $scene.scene $id > $id.csv || exit /b 1"
            echo "set IGARAPE_MIRROR_$h="
        done
    done
} | awk '{printf "%s\r\n", $0}' > "$out/run.cmd"
cfg=$HOME/.ssh/igarape_config
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job_sftp
cd $job_sftp
put $out/asase.exe
put $out/run.cmd
put $out/revision.txt
put $out/timing.scene
put $out/clip.scene
END
/usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && run.cmd"
