#!/bin/sh
# Use matching input for the CPU, indirect and deliberately incomplete views.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) echo "usage: $0 NAME" >&2; exit 2 ;; esac
case "${2:-}" in
    "") job="CULL-$1"; rounds="sample 1 2 3 4"; scenes="canopy water walk" ;;
    clock) job="CULL-$1-clock"; rounds="1 2"; scenes="walk" ;;
    *) exit 2 ;;
esac
out="target/windows-link/$job"
prepare_windows_job "$job" 4096
build_windows asase
mkdir -p target/windows-link
mkdir "$out"
cp "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" >> "$out/revision.txt"
printf 'asase 0 10 24 156\n20 mark\n90 mark\n165 mark\n' > "$out/canopy.scene"
printf 'asase 15 1 24 156\n20 mark\n90 mark\n165 mark\n' > "$out/water.scene"
cp scenes/shore-input/discovery.scene "$out/walk.scene"
for kind in canopy water walk; do
    awk '$2!="mark" || $1==20; $1==1 && $2=="keys" {print "20 mark"}' "$out/$kind.scene" > "$out/$kind-time.scene"
done
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL PASS_TRACE WATER_LAYERS GPU_CULL CHECK_CULL WORLD_ONLY CULL_CLOCK MIRROR_1620 MIRROR_2160 MIRROR_CLIP MSAA_4 MSAA_8 SSAA_6K SSAA_8K SUN_2 SUN_4 FILM_2 FILM_4 CLIP_GLINT CLIP_LEAF CLIP_FEELER CLIP_FIN CLIP_CANOPY CLIP_BODY CLIP_BLADE; do
        echo "set IGARAPE_$key="
    done
    echo 'set IGARAPE_GPU_STAGES=1'
    echo 'set IGARAPE_MIRROR_1080=1'
    echo 'set IGARAPE_MSAA_2=1'
    if [ "${2:-}" = clock ]; then echo 'set IGARAPE_CULL_CLOCK=1'; fi
    for round in $rounds; do
        for kind in $scenes; do
            scene=$kind-time
            case "$round" in
                sample) order='audit cpu world'; scene=$kind
                    case "$kind" in
                        canopy) echo 'set IGARAPE_CLIP_CANOPY=1' ;;
                        water) echo 'set IGARAPE_MIRROR_CLIP=1' ;;
                    esac ;;
                1|3) order='cpu gpu' ;;
                2|4) order='gpu cpu' ;;
            esac
            for mode in $order; do
                id="$kind-$round-$mode"
                echo "echo $id"
                case "$mode" in
                    audit) echo 'set IGARAPE_CHECK_CULL=1'; echo 'set IGARAPE_GPU_CULL=1' ;;
                    gpu) echo 'set IGARAPE_GPU_CULL=1' ;;
                    world) echo 'set IGARAPE_WORLD_ONLY=1' ;;
                esac
                echo "asase.exe --observe $scene.scene $id > $id.csv || exit /b 1"
                for key in GPU_CULL CHECK_CULL WORLD_ONLY; do echo "set IGARAPE_$key="; done
            done
            echo 'set IGARAPE_CLIP_CANOPY='
            echo 'set IGARAPE_MIRROR_CLIP='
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
