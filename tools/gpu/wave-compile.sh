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
python3 -I -S -B - "$out" <<'PY'
from pathlib import Path
import hashlib, runpy, sys, zipfile
out = Path(sys.argv[1])
archive = out.parent/"dxc-v1.10.2611/dxc.zip"
sha = hashlib.sha256(archive.read_bytes()).hexdigest()
if sha != "c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113":
    raise ValueError("unexpected Microsoft DXC archive")
with zipfile.ZipFile(archive) as z:
    for name in ("dxc.exe","dxcompiler.dll","dxil.dll"):
        (out/name).write_bytes(z.read("bin\\x64\\"+name))
m = runpy.run_path("native/windows/shaders.py")
m["generate"](out)
direct = m["layout"].hlsl([r for r in m["r"].DIRECT if r[0].startswith("cull")])
(out/"cull.hlsl").write_text((out/"model.hlsl").read_text()+direct+
                             Path("native/windows/visibility.hlsl").read_text())
(out/"compiler.txt").write_text("v1.10.2611 "+sha+"\n")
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
