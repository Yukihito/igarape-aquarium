#!/bin/sh
# A fresh, self-contained Windows job. Keep the compiler out of the normal build.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
tools/gpu/reflection-compile.sh "${1:-}" indirect
job="Indirect-$1"
windows_job_paths "$job"
out="target/windows-link/$job"
test ! -e "$out/run.cmd"
unset IGARAPE_CULL_DXIL IGARAPE_DXR_DXIL IGARAPE_REFLECTION_DXIL
unset IGARAPE_REFRACTION_DXIL
unset IGARAPE_PENUMBRA_DXIL
export IGARAPE_INDIRECT_DXIL="$PWD/$out"
build_windows asase
cp "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" >> "$out/revision.txt"
# First swimmer's left flank at a leaf, first crawler crossing a chip,
# and the first swimmer taking off. The trajectories are untouched.
printf 'asase 1 53.78 24 156\n0 look 32 140\n0 zoom -0.35\n' > "$out/litter.scene"
printf 'asase 2 9.35 24 156\n0 look -152 37\n0 zoom -0.14\n' > "$out/chip.scene"
printf 'asase 1 17.10 24 156\n0 look 13 78\n0 zoom -0.18\n' > "$out/lift.scene"
for scene in litter chip lift; do
    printf '20 mark\n90 mark\n165 mark\n' >> "$out/$scene.scene"
done
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL WATER_LAYERS PASS_TRACE MIRROR_CLIP MIRROR_1620 MIRROR_2160 MSAA_4 MSAA_8 SSAA_6K SSAA_8K SUN_2 SUN_4 FILM_2 FILM_4 GPU_CULL FLIGHT_1 FLIGHT_2 FLIGHT_3 DXR_BUILD DXR_REFIT REFRACT_FLAT REFRACT_1 REFRACT_4 REFLECT_1 REFLECT_4 PEN_MAP PEN_1 PEN_4 PEN_16 CLIP_CANOPY CLIP_BODY CLIP_LEGS CLIP_FIN CLIP_LITTER GI_CTRL GI_COLOR GI_BLOCK GI_GREY GI_4 GI_16; do echo "set IGARAPE_$key="; done
    echo 'set IGARAPE_GPU_STAGES=1'
    echo 'set IGARAPE_MSAA_2=1'
    echo 'set IGARAPE_MIRROR_1080=1'
    # All modes record the same crop after the GPU end timestamp.
    for row in 'litter LITTER BASE CTRL COLOR BLOCK GREY 4 16' \
               'chip LEGS BLOCK GREY 4 16 BASE CTRL COLOR' \
               'lift FIN 4 16 BASE CTRL COLOR BLOCK GREY'; do
        set -- $row
        scene=$1
        flag=$2
        shift 2
        echo "set IGARAPE_CLIP_$flag=1"
        for mode do
            id="$scene-$mode"
            echo "echo $id"
            if [ "$mode" != BASE ]; then echo "set IGARAPE_GI_$mode=1"; fi
            echo "asase.exe --observe $scene.scene $id > $id.csv || exit /b 1"
            if [ "$mode" != BASE ]; then echo "set IGARAPE_GI_$mode="; fi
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
