#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
. tools/gpu/windows-env.sh
. tools/gpu/windows-job.sh
prepare_windows_job "Swim-${1:?supply a new job suffix}" 1024
out=target/windows-link/Swim-$1
src=tools/gpu/flume
case "${2:-main}" in
 main) jobs="$src/swims.txt" ;;
 timing) jobs="$src/timing.txt" ;;
 *) exit 2 ;;
esac
mkdir "$out"
"$ZIG" cc -target x86_64-windows-gnu -std=c++17 -fno-exceptions -fno-rtti -fms-extensions \
    -O2 -g0 "$src/swim.cpp" -ld3d12 -ldxgi -ld3dcompiler_47 -luuid -o "$out/swim.exe"
cp "$src/swim.hlsl" "$out/channel.hlsl"
{
    git rev-parse HEAD
    shasum -a 256 "$jobs" "$src/swim.cpp" "$src/channel.h" "$out/channel.hlsl" "$out/swim.exe"
} > "$out/revision.txt"
{
    echo '@echo off'
    while read -r name d rate phase bias tail glide pitch side save; do
        echo "echo $name"
        echo "swim.exe $name $d $rate $phase $bias $tail $glide $pitch $side $save || exit /b 1"
    done < "$jobs"
    echo 'echo done'
} | awk '{printf "%s\r\n",$0}' > "$out/run.cmd"
cfg=$HOME/.ssh/igarape_config
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job_sftp
cd $job_sftp
put $out/swim.exe
put $out/channel.hlsl
put $out/revision.txt
put $out/run.cmd
END
exec /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && run.cmd"
