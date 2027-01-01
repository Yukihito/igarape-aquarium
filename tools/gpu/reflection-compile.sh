#!/bin/sh
set -eu
cd "$(dirname "$0")/../.."
. tools/gpu/windows-job.sh
. tools/gpu/windows-env.sh
. tools/gpu/stage-dxc.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) exit 2 ;; esac
case "${2:-reflection}" in
    reflection) kind=Reflection; stage=reflection; entry=reflectStreet ;;
    refraction) kind=Refraction; stage=refraction; entry=refractBed ;;
    *) exit 2 ;;
esac
job="$kind-$1"
out="target/windows-link/$job"
prepare_windows_job "$job" 8192
mkdir "$out"
stage_dxc "$out"
unset IGARAPE_CULL_DXIL IGARAPE_DXR_DXIL IGARAPE_REFLECTION_DXIL IGARAPE_REFRACTION_DXIL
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
/usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && .\dxc.exe -T ps_6_5 -E $entry -O3 -HV 2018 -Fo $stage.dxil $stage.hlsl && .\dxc.exe -T vs_6_5 -E fullScreen -O3 -HV 2018 -Fo fullscreen.dxil $stage.hlsl"
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
cd $job_sftp
lcd $out
get $stage.dxil
get fullscreen.dxil
END
(cd "$out" && shasum -a 256 $stage.hlsl $stage.dxil fullscreen.dxil >> compiler.txt)
