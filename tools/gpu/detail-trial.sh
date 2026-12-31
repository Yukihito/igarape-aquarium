#!/bin/sh
# Keep the reflection at its normal 4K setting. The extra mark and lossless
# captures only happen on separate clip runs.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) echo "usage: $0 NAME" >&2; exit 2 ;; esac
first=leaf
last=fin
case "${2:-}" in
    SHADOW) first=canopy; middle=body; last=blade ;;
    SSAA) middle=glint ;;
    MSAA) middle=feeler ;;
    *) exit 2 ;;
esac
mode=$2
job="$mode-$1"
out="target/windows-link/$job"
prepare_windows_job "$job" 4096
build_windows asase
mkdir -p target/windows-link
mkdir "$out"
cp "$win_bin/asase.exe" "$out/"
git rev-parse HEAD > "$out/revision.txt"
git diff HEAD --binary | shasum -a 256 >> "$out/revision.txt"
shasum -a 256 "$out/asase.exe" >> "$out/revision.txt"
# Keep the view on a single subject. No selection or camera cuts.
if [ "$mode" = SHADOW ]; then
    echo 'asase 0 10 24 156' > "$out/canopy.scene"
    printf 'asase 1 22.4 24 156\n0 look -130 118\n0 zoom 0.06\n' > "$out/body.scene"
    cp "$out/body.scene" "$out/blade.scene"
else
    echo 'asase 11 1 24 156' > "$out/leaf.scene"
    if [ "$mode" = SSAA ]; then
        echo 'asase 16 10 24 156' > "$out/glint.scene"
    else
        echo 'asase 13 16 24 156' > "$out/feeler.scene"
        awk '$2!="mark" || $1==20' scenes/shore-input/wind.scene > "$out/control.scene"
    fi
    echo 'asase 1 24.5 24 156' > "$out/fin.scene"
    awk '$1==0' scenes/shore-input/hunt.scene >> "$out/fin.scene"
fi
for kind in "$first" "$middle" "$last"; do
    echo '20 mark' >> "$out/$kind.scene"
    if [ "$kind" = glint ]; then
        echo '42 tap -0.19 -0.05' >> "$out/$kind.scene"
    fi
    cp "$out/$kind.scene" "$out/$kind-clip.scene"
    printf '90 mark\n165 mark\n' >> "$out/$kind-clip.scene"
done

{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL WATER_LAYERS PASS_TRACE MIRROR_CLIP MIRROR_1620 MIRROR_2160 MSAA_2 MSAA_4 MSAA_8 SSAA_6K SSAA_8K CLIP_GLINT CLIP_LEAF CLIP_FEELER CLIP_FIN SUN_2 SUN_4 FILM_2 FILM_4 CLIP_CANOPY CLIP_BODY CLIP_BLADE; do
        echo "set IGARAPE_$key="
    done
    echo 'set IGARAPE_GPU_STAGES=1'
    echo 'set IGARAPE_MIRROR_1080=1'
    if [ "$mode" = SHADOW ]; then
        echo 'set IGARAPE_MSAA_2=1'
        set -- 'clip 2 4 1' '1 1 2 4' '2 2 4 1' '3 4 1 2'
    elif [ "$mode" = SSAA ]; then
        echo 'set IGARAPE_MSAA_2=1'
        set -- 'clip 6 8 4' '1 4 6 8' '2 6 8 4' '3 8 4 6'
    else
        echo 'asase.exe --observe control.scene control > control.csv || exit /b 1'
        set -- 'clip 8 4 2' '1 2 4 8' '2 4 8 2' '3 8 2 4'
    fi
    for row do
        set -- $row
        trial=$1
        shift
        for kind in "$first" "$middle" "$last"; do
            scene=$kind
            flag=$(printf '%s' "$kind" | tr 'a-z' 'A-Z')
            if [ "$trial" = clip ]; then
                echo "set IGARAPE_CLIP_$flag=1"
                scene="$kind-clip"
            fi
            for n do
                id="$kind-$trial-$n"
                echo "echo $id"
                option="MSAA_$n"
                if [ "$mode" = SHADOW ]; then
                    option="SUN_$n"
                    if [ "$kind" = blade ]; then option="FILM_$n"; fi
                    if [ "$n" = 1 ]; then option=""; fi
                elif [ "$mode" = SSAA ]; then
                    option="SSAA_${n}K"
                    if [ "$n" = 4 ]; then option=""; fi
                fi
                if [ -n "$option" ]; then echo "set IGARAPE_$option=1"; fi
                echo "asase.exe --observe $scene.scene $id > $id.csv || exit /b 1"
                if [ -n "$option" ]; then echo "set IGARAPE_$option="; fi
            done
            echo "set IGARAPE_CLIP_$flag="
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
/usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && run.cmd"
