#!/bin/sh
# A fresh, self-contained Windows job. Use the existing D3D12 shader compiler.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
job="Tissue-${1:?supply a new job suffix}"
prepare_windows_job "$job" 12288
out="target/windows-link/$job"
mkdir "$out"
unset IGARAPE_CULL_DXIL IGARAPE_DXR_DXIL IGARAPE_REFLECTION_DXIL
unset IGARAPE_REFRACTION_DXIL
unset IGARAPE_PENUMBRA_DXIL
unset IGARAPE_INDIRECT_DXIL
build_windows "asase,specimen"
cp "$win_bin/specimen.exe" "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" "$out/specimen.exe" >> "$out/revision.txt"
# Identical mount and motion, varying only light direction. The street
# scenes repeat the leaf and take-off observations from studies 13 and 15.
printf 'specimen 1 3.6 24 156\n0 play\n' > "$out/rim.scene"
cp "$out/rim.scene" "$out/front.scene"
printf 'asase 1 53.78 24 156\n0 look 32 140\n0 zoom -0.35\n' > "$out/leaf.scene"
printf 'asase 1 17.10 24 156\n0 look 13 78\n0 zoom -0.18\n' > "$out/lift.scene"
for scene in rim front leaf lift; do
    printf '20 mark\n90 mark\n165 mark\n' >> "$out/$scene.scene"
done
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL WATER_LAYERS PASS_TRACE MIRROR_CLIP MIRROR_1620 MIRROR_2160 MSAA_4 MSAA_8 SSAA_6K SSAA_8K SUN_2 SUN_4 FILM_2 FILM_4 GPU_CULL FLIGHT_1 FLIGHT_2 FLIGHT_3 DXR_BUILD DXR_REFIT REFRACT_FLAT REFRACT_1 REFRACT_4 REFLECT_1 REFLECT_4 PEN_MAP PEN_1 PEN_4 PEN_16 CLIP_CANOPY CLIP_BODY CLIP_LEGS CLIP_FIN CLIP_LITTER CLIP_PLUME GI_CTRL GI_COLOR GI_BLOCK GI_GREY GI_4 GI_16 CAUST_OFF CAUST_FLAT CAUST_WIND CAUST_7 CAUST_13 FOG_LOSS FOG_OPEN FOG_SUN FOG_4 FOG_16 MOUNT_4K TISSUE_FIN TISSUE_SKIN TISSUE_POINT TISSUE_4 TISSUE_12; do echo "set IGARAPE_$key="; done
    echo 'set IGARAPE_GPU_STAGES=1'
    echo 'set IGARAPE_MSAA_2=1'
    echo 'set IGARAPE_MIRROR_1080=1'
    for row in 'rim MOUNT_4K BASE FIN SKIN POINT 4 12' \
               'front MOUNT_4K 12 4 POINT SKIN FIN BASE' \
               'leaf CLIP_LITTER SKIN POINT 4 12 BASE FIN' \
               'lift CLIP_FIN 4 12 BASE FIN SKIN POINT'; do
        set -- $row
        scene=$1
        flag=$2
        shift 2
        case $scene in
            rim) app='specimen.exe --backlight' ;;
            front) app=specimen.exe ;;
            *) app=asase.exe ;;
        esac
        echo "set IGARAPE_$flag=1"
        for mode do
            id="$scene-$mode"
            echo "echo $id"
            if [ "$mode" != BASE ]; then echo "set IGARAPE_TISSUE_$mode=1"; fi
            echo "$app --observe $scene.scene $id > $id.csv || exit /b 1"
            if [ "$mode" != BASE ]; then echo "set IGARAPE_TISSUE_$mode="; fi
        done
        echo "set IGARAPE_$flag="
    done
    echo 'echo done'
} | awk '{printf "%s\r\n", $0}' > "$out/run.cmd"
cfg=$HOME/.ssh/igarape_config
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job_sftp
cd $job_sftp
put $out/specimen.exe
put $out/asase.exe
put $out/run.cmd
put $out/revision.txt
put $out/*.scene
END
exec /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && run.cmd"
