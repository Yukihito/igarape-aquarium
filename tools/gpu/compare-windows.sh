#!/bin/sh
# Capture a matched turn or walk on both GPUs. Only the standalone EXE and tape
# cross the LAN. Leave the executable under the dedicated Windows account.
set -eu
cd "$(dirname "$0")/../.."
. tools/build.sh
. tools/gpu/windows-job.sh
cfg=$HOME/.ssh/igarape_config
host=igarape-gpu
app=${1:-specimen}
case "$app/${2:-}" in
    specimen/) tape=scenes/specimen/swim.scene ;;
    asase/|asase/route) tape=scenes/shore-input/route.scene ;;
    asase/discovery|asase/morning|asase/wind|asase/bank|asase/hunt|asase/encounters|asase/trail|asase/silt) tape=scenes/shore-input/$2.scene ;;
    asase/optics|asase/shafts|asase/flats|asase/pad|asase/exposure) tape=scenes/shore-input/$2.scene ;;
    asase/escape|asase/tracks) tape=scenes/shore/$2.scene ;;
    *) echo "usage: $0 [specimen|asase [route|discovery|morning|wind|bank|hunt|encounters|trail|silt|escape|tracks|optics|shafts|flats|pad|exposure]]" >&2; exit 2 ;;
esac
build_mac "$app"
build_windows "$app"
mkdir -p target/windows-link
dir=$(mktemp -d "target/windows-link/$app-dx12-XXXXXXXX")
job=$(basename "$dir")
prepare_windows_job "$job" 2048
cp "$win_bin/$app.exe" "$dir/$app.exe"
echo "Local results: $dir"
git rev-parse HEAD > "$dir/revision.txt"
if ! git diff --quiet HEAD --; then echo '+ modified' >> "$dir/revision.txt"; fi
"$mac_bin/$app" --observe "$tape" "$dir/metal"
/usr/bin/sftp -F "$cfg" -b - "$host" <<END
mkdir $job_sftp
cd $job_sftp
put $dir/$app.exe
put $tape
END
layers=''
if [ "${2:-}" = discovery ]; then layers='set "IGARAPE_WATER_LAYERS=1" && '; fi
/usr/bin/ssh -T -F "$cfg" "$host" "cd /d $job_cmd && ${layers}$app.exe --observe ${tape##*/} windows && set \"IGARAPE_TEST_WINDOW=1\" && $app.exe"
/usr/bin/sftp -F "$cfg" -b - "$host" <<END
cd $job_sftp
lcd $dir
get -R windows
END
if [ "$app" = asase ]; then
    mode=--street
    flag=IGARAPE_DRAW_ALL
    if [ "${2:-}" = morning ]; then
        mode=--morning
        flag=IGARAPE_LIVE_ROAD
    fi
    /usr/bin/ssh -T -F "$cfg" "$host" "cd /d $job_cmd && set \"$flag=1\" && asase.exe --observe ${tape##*/} full"
    /usr/bin/sftp -F "$cfg" -b - "$host" <<END
cd $job_sftp
lcd $dir
get -R full
END
    python3 -I -S -B tools/gpu/compare-windows.py "$mode" "$dir/metal" "$dir/windows" "$dir/full" "${2:-route}"
else
    python3 -I -S -B tools/gpu/compare-windows.py "$dir/metal" "$dir/windows"
fi
