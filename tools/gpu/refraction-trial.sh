#!/bin/sh
# A fresh, self-contained Windows job. Keep the compiler out of the normal build.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
tools/gpu/reflection-compile.sh "${1:-}" refraction
job="Refraction-$1"
windows_job_paths "$job"
out="target/windows-link/$job"
test ! -e "$out/run.cmd"
unset IGARAPE_CULL_DXIL IGARAPE_DXR_DXIL IGARAPE_REFLECTION_DXIL
export IGARAPE_REFRACTION_DXIL="$PWD/$out"
build_windows asase
cp "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" >> "$out/revision.txt"
# Follow the third swimmer through the lip of its hollow.
cat > "$out/rise.scene" <<'END'
asase 1 17.6 24 240
0 previous
0 look -70 10
20 mark
95 mark
145 mark
231 mark
END
awk '$2!="mark" || $1==20' "$out/rise.scene" > "$out/clip.scene"
# An oblique view across the boundary between exposed pavement and sand.
printf 'asase 15 0 24 132\n20 mark\n45 tap 0.30 -0.08\n76 mark\n130 mark\n' > "$out/lip.scene"
# Keep the same overhead view as the first DXR diagnostic.
printf 'asase 1 22.4 24 132\n0 look -130 118\n0 zoom 0.06\n20 mark\n45 tap 0 0\n68 mark\n128 mark\n' > "$out/back.scene"
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL WATER_LAYERS PASS_TRACE MIRROR_CLIP MIRROR_1620 MIRROR_2160 MSAA_4 MSAA_8 SSAA_6K SSAA_8K SUN_2 SUN_4 FILM_2 FILM_4 GPU_CULL FLIGHT_1 FLIGHT_2 FLIGHT_3 DXR_BUILD DXR_REFIT; do echo "set IGARAPE_$key="; done
    echo 'set IGARAPE_GPU_STAGES=1'
    echo 'set IGARAPE_MSAA_2=1'
    echo 'set IGARAPE_MIRROR_1080=1'
    echo 'set IGARAPE_CLIP_RISE='
    for jobset in 'rise BASE FLAT 1 4' 'back 4 1 BASE FLAT' 'lip 1 BASE 4 FLAT' 'clip BASE 1'; do
        set -- $jobset
        scene=$1
        shift
        if [ "$scene" = clip ]; then echo 'set IGARAPE_CLIP_RISE=1'; fi
        for mode do
            id="$scene-$mode"
            echo "echo $id"
            for key in REFRACT_FLAT REFRACT_1 REFRACT_4 REFLECT_1 REFLECT_4; do echo "set IGARAPE_$key="; done
            if [ "$mode" != BASE ]; then echo "set IGARAPE_REFRACT_$mode=1"; fi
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
