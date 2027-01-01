# Shared by the two opt-in Windows experiments. Use a fresh job.
stage_dxc() {
    python3 -I -S -B - "$1" <<'PY'
from pathlib import Path
import hashlib, sys, zipfile
out = Path(sys.argv[1])
archive = out.parent/"dxc-v1.10.2611/dxc.zip"
sha = hashlib.sha256(archive.read_bytes()).hexdigest()
if sha != "c3a3a2ae487b80907671eb2b141749a875fe316f50de228d1bf20eb96374f113":
    raise ValueError("unexpected Microsoft DXC archive")
with zipfile.ZipFile(archive) as z:
    for name in ("dxc.exe","dxcompiler.dll","dxil.dll"):
        (out/name).write_bytes(z.read("bin\\x64\\"+name))
(out/"compiler.txt").write_text("v1.10.2611 "+sha+"\n")
PY
}
