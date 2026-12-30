#!/bin/sh
# Capture a matched turn on both GPUs. Only the standalone EXE and tape
# cross the LAN. Leave the executable under the dedicated Windows account.
set -eu
cd "$(dirname "$0")/../.."
cfg=$HOME/.ssh/igarape_config
host=igarape-gpu
tape=scenes/specimen/swim.scene
cargo build --locked --offline --release --bin specimen
tools/gpu/build-windows.sh
mkdir -p target/windows-link
dir=$(mktemp -d target/windows-link/specimen-dx12-XXXXXXXX)
job=$(basename "$dir")
echo "Local results: $dir"
target/release/specimen --observe "$tape" "$dir/metal"
/usr/bin/sftp -F "$cfg" -b - "$host" <<END
mkdir $job
cd $job
put target/x86_64-pc-windows-gnu/release/specimen.exe
put $tape
END
/usr/bin/ssh -T -F "$cfg" "$host" "cd $job && specimen.exe --observe swim.scene windows && set \"IGARAPE_TEST_WINDOW=1\" && specimen.exe"
/usr/bin/sftp -F "$cfg" -b - "$host" <<END
cd $job
lcd $dir
get -R windows
END
python3 tools/gpu/compare-windows.py "$dir/metal" "$dir/windows"
