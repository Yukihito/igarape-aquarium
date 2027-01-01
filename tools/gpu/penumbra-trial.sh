#!/bin/sh
# A fresh, self-contained Windows job. Keep the compiler out of the normal build.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
tools/gpu/reflection-compile.sh "${1:-}" penumbra
job="Penumbra-$1"
windows_job_paths "$job"
out="target/windows-link/$job"
test ! -e "$out/run.cmd"
unset IGARAPE_CULL_DXIL IGARAPE_DXR_DXIL IGARAPE_REFLECTION_DXIL
unset IGARAPE_REFRACTION_DXIL
export IGARAPE_PENUMBRA_DXIL="$PWD/$out"
build_windows asase
cp "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" >> "$out/revision.txt"
# Same cameras as the map-resolution and detail trials. Capture clips
# separately so readbacks and the extra PNGs stay outside the timed trials.
printf 'asase 0 10 24 156\n' > "$out/canopy.scene"
printf 'asase 1 22.4 24 156\n0 look -130 118\n0 zoom 0.06\n' > "$out/body.scene"
printf 'asase 13 16 24 156\n' > "$out/legs.scene"
printf 'asase 2 16 24 156\n0 look -152 37\n0 zoom -0.14\n' > "$out/walk.scene"
for scene in canopy body legs walk; do
    echo '20 mark' >> "$out/$scene.scene"
    cp "$out/$scene.scene" "$out/$scene-clip.scene"
    printf '90 mark\n165 mark\n' >> "$out/$scene-clip.scene"
done
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL WATER_LAYERS PASS_TRACE MIRROR_CLIP MIRROR_1620 MIRROR_2160 MSAA_4 MSAA_8 SSAA_6K SSAA_8K SUN_2 SUN_4 FILM_2 FILM_4 GPU_CULL FLIGHT_1 FLIGHT_2 FLIGHT_3 DXR_BUILD DXR_REFIT REFRACT_FLAT REFRACT_1 REFRACT_4 REFLECT_1 REFLECT_4 PEN_MAP PEN_1 PEN_4 PEN_16 CLIP_CANOPY CLIP_BODY CLIP_LEGS; do echo "set IGARAPE_$key="; done
    echo 'set IGARAPE_GPU_STAGES=1'
    echo 'set IGARAPE_MSAA_2=1'
    echo 'set IGARAPE_MIRROR_1080=1'
    for row in 'legs BASE 1 HI 4 MAP 16' 'body HI 4 MAP 16 BASE 1' 'canopy MAP 16 BASE 1 HI 4' 'walk 4 BASE 16 HI 1 MAP' \
               'legs-clip BASE 4 16' 'body-clip BASE 4 16' 'canopy-clip BASE 1 4 16' 'walk-clip BASE 4 16'; do
        set -- $row
        scene=$1
        shift
        flag=$(printf '%s' "$scene" | cut -d- -f1 | tr 'a-z' 'A-Z')
        if [ "$flag" = WALK ]; then flag=LEGS; fi
        case $scene in *-clip) echo "set IGARAPE_CLIP_$flag=1";; esac
        for mode do
            id="$scene-$mode"
            echo "echo $id"
            case $mode in
                BASE) key= ;;
                HI) key=SUN_2 ;;
                *) key=PEN_$mode ;;
            esac
            if [ -n "$key" ]; then echo "set IGARAPE_$key=1"; fi
            echo "asase.exe --observe $scene.scene $id > $id.csv || exit /b 1"
            if [ -n "$key" ]; then echo "set IGARAPE_$key="; fi
        done
        echo "set IGARAPE_CLIP_$flag="
    done
    echo 'echo done'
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
