#!/bin/sh
set -eu
cd "$(dirname "$0")/../../.."
. tools/gpu/windows-env.sh
. tools/gpu/windows-job.sh
prepare_windows_job "Foil-${1:?supply a new job suffix}" 1024
out=target/windows-link/Foil-$1
mkdir "$out"
src=tools/gpu/flume
"$ZIG" cc -target x86_64-windows-gnu -std=c++17 -fno-exceptions -fno-rtti -fms-extensions \
    -O2 -g0 "$src/foil.cpp" -ld3d12 -ldxgi -ld3dcompiler_47 -luuid -o "$out/foil.exe"
{ echo '#define FIN'; cat "$src/channel.hlsl" "$src/foil.hlsl"; } > "$out/channel.hlsl"
{
    git rev-parse HEAD
    shasum -a 256 "$src/strokes.txt" "$src/foil.cpp" "$src/channel.h" "$out/channel.hlsl" "$out/foil.exe"
} > "$out/revision.txt"
{
    echo '@echo off'
    while read -r name d rate a f angle mode; do
        echo "echo $name"
        echo "foil.exe $name $d $rate $a $f $angle $mode || exit /b 1"
    done < "$src/strokes.txt"
    echo 'echo done'
} | awk '{printf "%s\r\n",$0}' > "$out/run.cmd"
cfg=$HOME/.ssh/igarape_config
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job_sftp
cd $job_sftp
put $out/foil.exe
put $out/channel.hlsl
put $out/revision.txt
put $out/run.cmd
END
exec /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && run.cmd"
