#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
. tools/gpu/windows-job.sh
. tools/gpu/windows-env.sh
. tools/gpu/stage-dxc.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) exit 2 ;; esac
case "${2:-reflection}" in
    reflection) kind=Reflection; stage=reflection; entry=reflectStreet ;;
    waterside) kind=Waterside; stage=waterside; entry=water ;;
    underwater) kind=Underwater; stage=underwater; entry=refractWater ;;
    refraction) kind=Refraction; stage=refraction; entry=refractBed ;;
    indirect) kind=Indirect; stage=indirect; entry=litRoad ;;
    penumbra) kind=Penumbra; stage=penumbra; entry=litRoad ;;
    *) exit 2 ;;
esac
job="$kind-$1"
out="target/windows-link/$job"
prepare_windows_job "$job" 8192
mkdir "$out"
stage_dxc "$out"
unset IGARAPE_INDIRECT_DXIL IGARAPE_PENUMBRA_DXIL IGARAPE_CULL_DXIL IGARAPE_DXR_DXIL IGARAPE_REFLECTION_DXIL IGARAPE_REFRACTION_DXIL
cargo build --target x86_64-pc-windows-gnu --release --offline --locked --no-default-features --features asase --bin asase --message-format=json > "$out/build.jsonl"
headers=$(python3 -I -S -B -c '
import json,sys
path,=[r["out_dir"] for r in map(json.loads,sys.stdin) if r["reason"]=="build-script-executed" and "#igarape@" in r["package_id"]]
print(path)' < "$out/build.jsonl")
python3 -I -S -B tools/gpu/reflection-source.py "$out" "$headers" "$stage"
cfg=$HOME/.ssh/igarape_config
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job_sftp
cd $job_sftp
put $out/dxc.exe
put $out/dxcompiler.dll
put $out/dxil.dll
put $out/$stage.hlsl
END
vertex=fullScreen
vs=fullscreen
extra=""
if [ "$stage" = penumbra ] || [ "$stage" = indirect ]; then
    vertex=street
    vs=receiver
    extra="&& .\dxc.exe -T ps_6_5 -E liveRoad -O3 -HV 2018 -Fo live.dxil $stage.hlsl"
fi
if [ "$stage" = indirect ]; then
    for pair in "vs creature" "ps shell" "ps surface"; do
        set -- $pair
        extra="$extra && .\\dxc.exe -T ${1}_6_5 -E $2 -O3 -HV 2018 -Fo $2.dxil $stage.hlsl"
    done
fi
/usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && .\dxc.exe -T ps_6_5 -E $entry -O3 -HV 2018 -Fo $stage.dxil $stage.hlsl && .\dxc.exe -T vs_6_5 -E $vertex -O3 -HV 2018 -Fo $vs.dxil $stage.hlsl $extra"
{
    echo "cd $job_sftp"
    echo "lcd $out"
    echo "get $stage.dxil"
    echo "get $vs.dxil"
    if [ "$stage" = penumbra ] || [ "$stage" = indirect ]; then echo "get live.dxil"; fi
    if [ "$stage" = indirect ]; then
        for file in creature shell surface; do echo "get $file.dxil"; done
    fi
} | /usr/bin/sftp -F "$cfg" -b - igarape-gpu
(cd "$out" && shasum -a 256 "$stage.hlsl" *.dxil >> compiler.txt)
