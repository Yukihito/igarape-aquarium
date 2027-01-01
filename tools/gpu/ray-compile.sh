#!/bin/sh
# Offline input only. Stage the approved x64 compiler in its own Windows job.
set -eu
cd "$(dirname "$0")/../.."
. tools/gpu/windows-job.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) echo "usage: $0 NAME" >&2; exit 2 ;; esac
job="DXR-$1"
out="target/windows-link/$job"
prepare_windows_job "$job" 4096
mkdir "$out"
. tools/gpu/stage-dxc.sh
stage_dxc "$out"
python3 -I -S -B - "$out" <<'PY'
from pathlib import Path
import runpy, sys
out = Path(sys.argv[1])
runpy.run_path("native/windows/shaders.py")["generate"](out)
win = Path("native/windows")
vertex = (win/"bindings.hlsl").read_text().split("struct Surface")[0]
(out/"primary.hlsl").write_text((out/"model.hlsl").read_text()+vertex+
    Path("assets/shore_projection.h").read_text()+(win/"primary.hlsl").read_text())
PY
cfg=$HOME/.ssh/igarape_config
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job_sftp
cd $job_sftp
put $out/dxc.exe
put $out/dxcompiler.dll
put $out/dxil.dll
put $out/primary.hlsl
END
/usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && .\dxc.exe -T cs_6_5 -E primary -O3 -HV 2021 -Ges -Fo primary.dxil primary.hlsl"
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
cd $job_sftp
lcd $out
get primary.dxil
END
(cd "$out" && shasum -a 256 primary.hlsl primary.dxil >> compiler.txt)
