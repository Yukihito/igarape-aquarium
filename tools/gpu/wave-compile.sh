#!/bin/sh
# Offline input only. Stage the approved x64 compiler in its own Windows job.
set -eu
cd "$(dirname "$0")/../.."
. tools/gpu/windows-job.sh
case "${1:-}" in ''|*[!A-Za-z0-9_-]*) echo "usage: $0 NAME" >&2; exit 2 ;; esac
job="WAVE-$1"
out="target/windows-link/$job"
prepare_windows_job "$job" 4096
mkdir "$out"
. tools/gpu/stage-dxc.sh
stage_dxc "$out"
python3 -I -S -B - "$out" <<'PY'
from pathlib import Path
import runpy, sys
out = Path(sys.argv[1])
m = runpy.run_path("native/windows/shaders.py")
m["generate"](out)
direct = m["layout"].hlsl([r for r in m["r"].DIRECT if r[0].startswith("cull")])
(out/"cull.hlsl").write_text((out/"model.hlsl").read_text()+direct+
                             Path("native/windows/visibility.hlsl").read_text())
PY
cfg=$HOME/.ssh/igarape_config
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
mkdir $job_sftp
cd $job_sftp
put $out/dxc.exe
put $out/dxcompiler.dll
put $out/dxil.dll
put $out/cull.hlsl
END
for variant in shared wave; do
    flag=''
    if [ "$variant" = wave ]; then flag='-D IGARAPE_WAVE=1'; fi
    /usr/bin/ssh -T -F "$cfg" igarape-gpu "cd /d $job_cmd && .\dxc.exe -T cs_6_0 -E chooseDraws -O3 -HV 2021 -Ges $flag -Fo $variant.dxil -Fc $variant.txt cull.hlsl"
done
/usr/bin/sftp -F "$cfg" -b - igarape-gpu <<END
cd $job_sftp
lcd $out
get shared.dxil
get wave.dxil
get shared.txt
get wave.txt
END
(cd "$out" && shasum -a 256 cull.hlsl shared.dxil wave.dxil shared.txt wave.txt >> compiler.txt)
