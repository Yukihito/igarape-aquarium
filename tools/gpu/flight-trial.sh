#!/bin/sh
# Compare a bounded FIFO with identical input and a single direct queue.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) echo "usage: $0 NAME" >&2; exit 2 ;; esac
job="FLIGHT-$1"
out="target/windows-link/$job"
prepare_windows_job "$job" 4096
unset IGARAPE_CULL_DXIL
build_windows asase
mkdir "$out"
cp "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" >> "$out/revision.txt"
cp scenes/shore-input/discovery.scene "$out/walk.scene"
awk '$2!="mark"; $1==1 && $2=="keys" {print "20 mark"}' "$out/walk.scene" > "$out/walk-time.scene"
printf 'asase 15 1 24 156\n20 mark\n38 mark\n59 mark\n62 mark\n84 mark\n90 mark\n165 mark\n' > "$out/resize.scene"
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL PASS_TRACE WATER_LAYERS GPU_CULL CHECK_CULL DXC_SHARED DXC_WAVE CULL_BATCH WORLD_ONLY CULL_CLOCK MIRROR_1620 MIRROR_2160 MIRROR_CLIP MSAA_4 MSAA_8 SSAA_6K SSAA_8K SUN_2 SUN_4 FILM_2 FILM_4 CLIP_GLINT CLIP_LEAF CLIP_FEELER CLIP_FIN CLIP_CANOPY CLIP_BODY CLIP_BLADE FLIGHT_1 FLIGHT_2 FLIGHT_3 ASYNC_BASE ASYNC_SERIAL ASYNC_WAVES; do
        echo "set IGARAPE_$key="
    done
    for key in GPU_STAGES MIRROR_1080 MSAA_2; do echo "set IGARAPE_$key=1"; done
    for round in resize sample 1 2 3 paced; do
        scene=walk-time
        echo 'set IGARAPE_FLIGHT_RESIZE='
        echo 'set IGARAPE_FLIGHT_60='
        case "$round" in
            resize) scene=resize; echo 'set IGARAPE_FLIGHT_RESIZE=1'; order='3 1 2' ;;
            sample) scene=walk; order='1 2 3' ;;
            1) order='1 2 3' ;;
            2) order='2 3 1' ;;
            3) order='3 1 2' ;;
            paced) echo 'set IGARAPE_FLIGHT_60=1'; order='2 1 3' ;;
        esac
        for depth in $order; do
            id="$round-$depth"
            echo "echo $id"
            echo "set IGARAPE_FLIGHT_$depth=1"
            echo "asase.exe --observe $scene.scene $id > $id.csv || exit /b 1"
            echo "set IGARAPE_FLIGHT_$depth="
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
