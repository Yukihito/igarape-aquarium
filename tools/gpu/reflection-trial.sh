#!/bin/sh
# A fresh, self-contained Windows job. Keep the compiler out of the normal build.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
tools/gpu/reflection-compile.sh "${1:-}"
job="Reflection-$1"
windows_job_paths "$job"
out="target/windows-link/$job"
test ! -e "$out/run.cmd"
unset IGARAPE_CULL_DXIL IGARAPE_DXR_DXIL IGARAPE_REFRACTION_DXIL
export IGARAPE_REFLECTION_DXIL="$PWD/$out"
build_windows asase
cp "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" >> "$out/revision.txt"
# Cross the reflected wires with two distinct contact rings after the gust.
awk '$1==400 {print "345 tap 0.64 0.41\n351 tap 0.89 0.49\n378 mark"}
     $2!="mark" || $1==20 || $1==251 || $1==479' scenes/shore-input/wind.scene > "$out/wind.scene"
awk '$2!="mark" || $1==20' "$out/wind.scene" > "$out/timing.scene"
awk '$2!="mark" || $1==22 || $1==145 || $1==173' scenes/shore-input/bank.scene > "$out/bank.scene"
awk '$1=="asase" {print "asase 5 0 24 336"; next} $1==0 || $1==1 || $1==80 || $1==331' scenes/shore-input/discovery.scene > "$out/street.scene"
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL WATER_LAYERS PASS_TRACE MIRROR_CLIP MIRROR_1620 MIRROR_2160 MSAA_4 MSAA_8 SSAA_6K SSAA_8K SUN_2 SUN_4 FILM_2 FILM_4 GPU_CULL FLIGHT_1 FLIGHT_2 FLIGHT_3 DXR_BUILD DXR_REFIT; do echo "set IGARAPE_$key="; done
    echo 'set IGARAPE_GPU_STAGES=1'
    echo 'set IGARAPE_MSAA_2=1'
    for jobset in 'bank 1 BASE 4 HI' 'street 4 HI BASE 1' 'timing BASE 1 HI 4' 'wind HI 4 1 BASE'; do
        set -- $jobset
        scene=$1
        shift
        if [ "$scene" = wind ]; then echo 'set IGARAPE_MIRROR_CLIP=1'; fi
        for mode do
            id="$scene-$mode"
            echo "echo $id"
            for key in REFLECT_1 REFLECT_4 MIRROR_1080 MIRROR_2160; do echo "set IGARAPE_$key="; done
            if [ "$mode" = HI ]; then echo 'set IGARAPE_MIRROR_2160=1'
            else echo 'set IGARAPE_MIRROR_1080=1'; fi
            case "$mode" in 1|4) echo "set IGARAPE_REFLECT_$mode=1" ;; esac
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
