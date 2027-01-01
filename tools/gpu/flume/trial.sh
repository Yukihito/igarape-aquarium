#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
. tools/gpu/windows-env.sh
. tools/gpu/windows-job.sh
prepare_windows_job "Flume-${1:?supply a new job suffix}" 1024
out=target/windows-link/Flume-$1
mkdir "$out"
src=tools/gpu/flume
"$ZIG" cc -target x86_64-windows-gnu -std=c++17 -fno-exceptions -fno-rtti -fms-extensions \
    -O2 -g0 "$src/driver.cpp" -ld3d12 -ldxgi -ld3dcompiler_47 -luuid -o "$out/flume.exe"
cp "$src/channel.hlsl" "$out/"
{
    git rev-parse HEAD
    shasum -a 256 "$src/driver.cpp" "$src/channel.h" "$out/channel.hlsl" "$out/flume.exe"
} > "$out/revision.txt"
{
    echo '@echo off'
    for pair in 20-25 40-25 60-25 40-50 20-50 60-50; do
        echo "flume.exe shear-$pair ${pair%-*} ${pair#*-} 0 0 || exit /b 1"
    done
    echo "flume.exe steady 40 25 20 1 || exit /b 1"
    echo "flume.exe coarse 20 25 100 0 || exit /b 1"
    echo "flume.exe middle 40 25 100 1 || exit /b 1"
    echo "flume.exe half 40 50 100 0 || exit /b 1"
    echo "flume.exe fine 60 25 100 0 || exit /b 1"
    echo "flume.exe matched 20 50 100 0 || exit /b 1"
    echo "flume.exe refined 60 50 100 1 || exit /b 1"
    echo 'echo done'
} | awk '{printf "%s\r\n",$0}' > "$out/run.cmd"
cfg=$HOME/.ssh/igarape_config
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job_sftp
cd $job_sftp
put $out/flume.exe
put $out/channel.hlsl
put $out/revision.txt
put $out/run.cmd
END
exec /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && run.cmd"
