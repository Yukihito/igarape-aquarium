#!/bin/sh
# Keep a single outstanding frame, vary only how wave work is queued.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) echo "usage: $0 NAME" >&2; exit 2 ;; esac
job="ASYNC-$1"
out="target/windows-link/$job"
prepare_windows_job "$job" 4096
unset IGARAPE_CULL_DXIL
build_windows asase
mkdir "$out"
cp "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" >> "$out/revision.txt"
# Continue the discovery walk by looking up (no wave grid) and back down.
sed 's/^asase 5 0 24 756$/asase 5 0 24 1116/' scenes/shore-input/discovery.scene > "$out/walk.scene"
printf '780 look 0 -580\n850 mark\n960 look 0 675\n960 mark\n1090 mark\n' >> "$out/walk.scene"
awk '$2!="mark"; $1==1 && $2=="keys" {print "20 mark"}' "$out/walk.scene" > "$out/walk-time.scene"
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL PASS_TRACE WATER_LAYERS GPU_CULL CHECK_CULL DXC_SHARED DXC_WAVE CULL_BATCH WORLD_ONLY CULL_CLOCK MIRROR_1620 MIRROR_2160 MIRROR_CLIP MSAA_4 MSAA_8 SSAA_6K SSAA_8K SUN_2 SUN_4 FILM_2 FILM_4 CLIP_GLINT CLIP_LEAF CLIP_FEELER CLIP_FIN CLIP_CANOPY CLIP_BODY CLIP_BLADE FLIGHT_2 FLIGHT_3 FLIGHT_60 FLIGHT_RESIZE ASYNC_BASE ASYNC_SERIAL ASYNC_WAVES; do
        echo "set IGARAPE_$key="
    done
    for key in GPU_STAGES MIRROR_1080 MSAA_2 FLIGHT_1; do echo "set IGARAPE_$key=1"; done
    for round in sample 1 2 3; do
        scene=walk-time
        case "$round" in
            sample) scene=walk; order='WAVES BASE SERIAL' ;;
            1) order='BASE SERIAL WAVES' ;;
            2) order='SERIAL WAVES BASE' ;;
            3) order='WAVES BASE SERIAL' ;;
        esac
        for mode in $order; do
            id="$round-$mode"
            echo "echo $id"
            echo "set IGARAPE_ASYNC_$mode=1"
            echo "asase.exe --observe $scene.scene $id > $id.csv || exit /b 1"
            echo "set IGARAPE_ASYNC_$mode="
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
put $out/*.scene
END
exec /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && run.cmd"
