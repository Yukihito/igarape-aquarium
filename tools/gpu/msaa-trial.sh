#!/bin/sh
# Keep the reflection at its normal 4K setting. The extra mark and lossless
# captures only happen on separate clip runs.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) echo "usage: $0 NAME" >&2; exit 2 ;; esac
job="MSAA-$1"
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
echo 'asase 11 1 24 156' > "$out/leaf.scene"
echo 'asase 13 16 24 156' > "$out/feeler.scene"
echo 'asase 1 24.5 24 156' > "$out/fin.scene"
awk '$1==0' scenes/shore-input/hunt.scene >> "$out/fin.scene"
for kind in leaf feeler fin; do
    echo '20 mark' >> "$out/$kind.scene"
    cp "$out/$kind.scene" "$out/$kind-clip.scene"
    printf '90 mark\n165 mark\n' >> "$out/$kind-clip.scene"
done
awk '$2!="mark" || $1==20' scenes/shore-input/wind.scene > "$out/control.scene"
{
    echo '@echo off'
    echo 'setlocal'
    for key in LIVE_ROAD DRAW_ALL WATER_LAYERS PASS_TRACE MIRROR_CLIP MIRROR_1620 MIRROR_2160 MSAA_2 MSAA_4 MSAA_8 CLIP_LEAF CLIP_FEELER CLIP_FIN; do
        echo "set IGARAPE_$key="
    done
    echo 'set IGARAPE_GPU_STAGES=1'
    echo 'set IGARAPE_MIRROR_1080=1'
    echo 'asase.exe --observe control.scene control > control.csv || exit /b 1'
    for row in 'clip 8 4 2' '1 2 4 8' '2 4 8 2' '3 8 2 4'; do
        set -- $row
        trial=$1
        shift
        for kind in leaf feeler fin; do
            scene=$kind
            flag=$(printf '%s' "$kind" | tr 'a-z' 'A-Z')
            if [ "$trial" = clip ]; then
                echo "set IGARAPE_CLIP_$flag=1"
                scene="$kind-clip"
            fi
            for n do
                id="$kind-$trial-$n"
                echo "echo $id"
                echo "set IGARAPE_MSAA_$n=1"
                echo "asase.exe --observe $scene.scene $id > $id.csv || exit /b 1"
                echo "set IGARAPE_MSAA_$n="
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
