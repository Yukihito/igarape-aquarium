"""4-C. Isolate owner writes from two uses of the same MSAA target."""
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
ab = runpy.run_path(str(here / "trial.py"))
obs, tr, require = (ab[k] for k in ("obs", "tr", "require"))
scenes = ab["scenes"]
modes = ("base", "write", "local", "general")
lab = Path("target/reuse-cost/lab")
win = lab / "native/windows"
dxil = lab / "assets/shore/dxr/underwater.dxil"


def replace(path, old, new):
    text = path.read_text()
    require(text.count(old) == 1, str(path) + " changed")
    path.write_text(text.replace(old, new))


def prepare():
    lab.mkdir(parents=True)
    for name in ("Cargo.toml", "Cargo.lock", "build.rs"):
        shutil.copyfile(name, lab/name)
    for name in ("src", "native", "assets"):
        shutil.copytree(name, lab/name)
    for name in ("tests", "tools", "scenes"):
        (lab/name).symlink_to(Path(name).resolve())
    # These opt-in hooks are identical in all four builds. No video capture
    # or extra replay draws in the timing sessions.
    replace(win/"asase.cpp", "        ReplayCrop detail{0, 0, 512, 288};", """
        if (GetEnvironmentVariableW(L"REUSE_CLIP", nullptr, 0)) {
            const bool twig = GetEnvironmentVariableW(L"REUSE_TWIG", nullptr, 0) != 0;
            ReplayCrop clip{twig ? 3328u : 1888u, twig ? 1360u : 840u, 512, 288};
            return replay(app, state, rec, path, 3840, 2160, &clip);
        }
        ReplayCrop detail{0, 0, 512, 288};""")
    replace(lab/"src/street/verge.rs", "    washout::plants(m);", """    washout::plants(m);
    if std::env::var_os("REUSE_TWIG").is_some() {
        let bark = Mat::Bark.skin(V(0.36, 0.26, 0.16));
        let a = V(4.02, -0.035, -5.34);
        let b = V(4.30, -0.014, -5.22);
        wood(m, bark, a, b, 0.015, 0.012, Grain::Along);
        wood(m, bark, b, V(4.56, 0.025, -5.29), 0.012, 0.006, Grain::Along);
        wood(m, bark, b, V(4.49, -0.018, -5.08), 0.008, 0.004, Grain::Along);
    }""")


def owners():
    # Reuse the instrumentation's ID writers, excluding its entire frame
    # replay, diagnostic shader, readback and extra passes.
    subprocess.run(["git", "apply", "--directory="+str(lab), "--exclude=**/host.h",
                    "--exclude=**/underwater.hlsl", "--exclude=**/asase.cpp",
                    str(here/"audit.patch")], check=True)
    require("auditPNG" not in (win/"asase.cpp").read_text(), "unexpected replay hooks")
    replace(win/"renderer.h", """    const char *auditPNG = nullptr;
    UINT auditMode = 0;
    Ref<Resource> owners, auditBuffer;""", "    Ref<Resource> owners;")
    cpp = win/"asase.cpp"
    for fn in ("streetSurface", "liveRoad", "litRoad", "leafWorld"):
        replace(cpp, '"'+fn+'"', '"audit_'+fn+'"')
    replace(cpp, 'PassBody,           "creature",         "shell"',
            'PassBody,           "creature",         "audit_shell"')
    replace(cpp, '#include "flight.h"', '#include "flight.h"\n#include "audit.h"')
    replace(cpp, '    wchar_t duration[8] = {};', '''    AuditGeometry labels;
    v=labels.label(v,UINT(n),ix,ranges->animalsStart);
    wchar_t duration[8] = {};''')


def policy():
    p = win/"underwater.hlsl"
    replace(p, 'float4 refractWater(Screen screen) : SV_Target {',
            (here/"match.hlsl").read_text() + '\nfloat4 refractWater(Screen screen) : SV_Target {')
    replace(p, 'if (needsHitColor(k,uv,clip.w,projected.a,hit.y)) {', '''bool refresh = any(uv != saturate(uv)) || clip.w <= 0. || projected.a >= 0. ||
                   abs(projected.a-hit.y) > .0025;
#if ONLY_SOIL_STONE
    if (k != ShoreSoil && k != ShoreStone) {
        refresh = needsHitColor(k,uv,clip.w,projected.a,hit.y);
    } else
#endif
    if (!refresh) {
        uint owner = animal ? 0x800000u+uint(mesh[tri.x].animal) : uint(-mesh[tri.x].animal);
        refresh = !sameSurface(uv, (owner<<8) | uint(k));
    }
    if (refresh) {''')


def build(dx, mode):
    subprocess.run(["bash", str(here/"build.sh"), "reuse-cost"], check=True)
    if mode:
        shutil.copyfile(lab.parent/"build/x86_64-pc-windows-gnu/release/asase.exe", dx/(mode+".exe"))


def setup(job):
    dx = Path("target/windows-link", job)
    dx.mkdir(parents=True)
    prepare()
    build(dx, "base")
    owners()
    build(dx, "write")
    policy()
    build(dx, None)
    src = (lab.parent/"underwater.hlsl").read_text()
    for mode in modes[2:]:
        (dx/(mode+".hlsl")).write_text(f"#define ONLY_SOIL_STONE {int(mode=='local')}\n"+src)
    subprocess.run(["bash", "-ec", '. tools/gpu/stage-dxc.sh; stage_dxc "$1"', "bash", str(dx)], check=True)
    ready = subprocess.check_output(["tools/gpu/windows-store.sh", "check", "4096"], text=True)
    require(ready.strip() == "READY", "storage")
    dst = tr["BASE"]+"experiments/"+job
    tr["sftp"](dx, ["mkdir /"+dst, "cd /"+dst, "put dxc.exe", "put dxcompiler.dll",
                    "put dxil.dll", "put local.hlsl", "put general.hlsl"])
    for mode in modes[2:]:
        ab["batch"](dst, fr".\dxc.exe -T ps_6_5 -E refractWater -O3 -HV 2018 -Fo {mode}.dxil {mode}.hlsl")
        tr["sftp"](dx, ["get /"+dst+"/"+mode+".dxil"])
        shutil.copyfile(dx/(mode+".dxil"), dxil)
        build(dx, mode)
        require(src == (lab.parent/"underwater.hlsl").read_text(), "shader changed")
    tr["sftp"](dx, ["cd /"+dst] + ["put "+m+".exe" for m in modes])


def runs(timing):
    if timing:
        # Balance both position and predecessor within each group of four.
        for round_id, order in enumerate(("0132", "1203", "2310", "3021")):
            for s in scenes:
                for i in order:
                    m = modes[int(i)]
                    yield f"{s}-{m}-{round_id}", s, m
    else:
        for s in ("bank", "edge"):
            for m in ("base", "local", "general"):
                yield s+"-"+m, s, m


def launch(job, timing):
    dx = Path("target/windows-link", job)
    name = "time" if timing else "video"
    lines = ["@echo off", "setlocal", "set IGARAPE_QUALITY_HIGH=1",
             "set REUSE_TWIG=", "set REUSE_CLIP=" + ("" if timing else "1")]
    files = [name+".cmd"]
    for s in (scenes if timing else ["bank", "edge"]):
        source = Path("scenes/shore-input", ("bank" if s=="edge" else s)+".scene")
        tape = [line for line in source.read_text().splitlines() if not line.endswith(" mark")]
        mark = 0 if timing else 145
        pos = next((i for i, line in enumerate(tape) if line[:1].isdigit() and
                    int(line.split()[0]) > mark), len(tape))
        tape.insert(pos, f"{mark} mark")
        key = name+"-"+s+".scene"
        (dx/key).write_text("\n".join(tape)+"\n")
        files.append(key)
    for tag, s, m in runs(timing):
        lines += ["echo "+tag, "set REUSE_TWIG="+("1" if s=="edge" else ""),
                  f".\\{m}.exe --observe {name}-{s}.scene {tag} > {tag}.csv || exit /b 1"]
    (dx/(name+".cmd")).write_bytes(("\r\n".join(lines)+"\r\n").encode())
    dst = tr["BASE"]+"experiments/"+job
    tr["sftp"](dx, ["cd /"+dst]+["put "+f for f in files])
    ab["batch"](dst, name+".cmd")


def fetch(job, timing):
    root = lab.parent/job
    root.mkdir(exist_ok=True, parents=True)
    name = "time" if timing else "video"
    # Limit the size of each remote inventory request.
    for s in (scenes if timing else ["bank", "edge"]):
        get, meta = [], []
        for tag, scene, _ in runs(timing):
            if s != scene:
                continue
            get.extend(tag+"/"+key for key in ("render.txt", "device.txt", "frames.csv"))
            meta.extend(tag+"/"+key for key in (*obs["TRACES"], "input.scene"))
            if timing:
                meta.append(tag+"/0000.png")
            else:
                get.extend([tag+"/wire.bgra", tag+"/0145.png"])
        obs["retrieve"](root, "experiments/"+job+"/", name+"-"+s, get+meta, get)


if __name__ == "__main__":
    action, job = sys.argv[1:]
    require(re.fullmatch("Reuse-[a-zA-Z0-9_-]+", job), "job")
    if action == "setup":
        setup(job)
    elif action in ("time", "video"):
        launch(job, action == "time")
    elif action in ("fetch-time", "fetch-video"):
        fetch(job, action == "fetch-time")
    else:
        raise ValueError(action)
