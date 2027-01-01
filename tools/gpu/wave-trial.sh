#!/bin/sh
# Run after wave-compile.sh with the same name, once per fresh experiment.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) echo "usage: $0 NAME" >&2; exit 2 ;; esac
job="WAVE-$1"
out="target/windows-link/$job"
prepare_windows_job "$job" 4096
(cd "$out" && test ! -e revision.txt && tail -n +2 compiler.txt | shasum -a 256 -c -)
export IGARAPE_CULL_DXIL="$PWD/$out"
build_windows asase
cp "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" >> "$out/revision.txt"
cp scenes/shore-input/discovery.scene "$out/walk.scene"
awk '$2!="mark"; $1==1 && $2=="keys" {print "20 mark"}' "$out/walk.scene" > "$out/walk-time.scene"
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL PASS_TRACE WATER_LAYERS WORLD_ONLY CULL_CLOCK MIRROR_1620 MIRROR_2160 MIRROR_CLIP MSAA_4 MSAA_8 SSAA_6K SSAA_8K SUN_2 SUN_4 FILM_2 FILM_4 CLIP_GLINT CLIP_LEAF CLIP_FEELER CLIP_FIN CLIP_CANOPY CLIP_BODY CLIP_BLADE; do
        echo "set IGARAPE_$key="
    done
    for key in GPU_STAGES GPU_CULL MIRROR_1080 MSAA_2; do echo "set IGARAPE_$key=1"; done
    for round in sample 1 b1 2 b2 3 b3; do
        scene=walk-time
        echo 'set IGARAPE_CHECK_CULL='
        echo 'set IGARAPE_CULL_BATCH='
        case "$round" in
            sample) echo 'set IGARAPE_CHECK_CULL=1'; scene=walk ;;
            b*) echo 'set IGARAPE_CULL_BATCH=1' ;;
        esac
        case "$round" in
            sample|1) order='fxc shared wave' ;;
            2) order='shared wave fxc' ;;
            3) order='wave fxc shared' ;;
            b1) order='wave shared fxc' ;;
            b2) order='fxc wave shared' ;;
            b3) order='shared fxc wave' ;;
        esac
        for mode in $order; do
            id="walk-$round-$mode"
            echo "echo $id"
            echo 'set IGARAPE_DXC_SHARED='
            echo 'set IGARAPE_DXC_WAVE='
            case "$mode" in
                shared) echo 'set IGARAPE_DXC_SHARED=1' ;;
                wave) echo 'set IGARAPE_DXC_WAVE=1' ;;
            esac
            echo "asase.exe --observe $scene.scene $id > $id.csv || exit /b 1"
        done
    done
} | awk '{printf "%s\r\n", $0}' > "$out/run.cmd"
cfg=$HOME/.ssh/igarape_config
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
cd $job_sftp
put $out/asase.exe
put $out/run.cmd
put $out/revision.txt
put $out/*.scene
END
exec /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && run.cmd"
