"""Offline lab copy, then DXC and D3D12 on the project Windows host."""
import json
from pathlib import Path
import re
import runpy
import shutil
import subprocess
import sys

here = Path(__file__).resolve().parent
obs = runpy.run_path(str(here.parent / "observation.py"))
tr = obs["transfer"]
require = obs["require"]
d = Path("target/reuse")
lab = d / "lab"
scenes = ["bank", "hill", "litter"]
tags = ["repeat", "map", "miss", "mix", "safe"]


def prepare():
    require(not lab.exists(), "lab already exists, use run to reuse it")
    lab.mkdir(parents=True)
    for name in ("Cargo.toml", "Cargo.lock", "build.rs"):
        shutil.copyfile(name, lab/name)
    for name in ("src", "native", "assets"):
        shutil.copytree(name, lab/name)
    for name in ("tests", "tools", "scenes"):
        (lab/name).symlink_to(Path(name).resolve())
    subprocess.run(["git", "apply", "--directory=" + str(lab), str(here/"audit.patch")], check=True)
    subprocess.run(["bash", str(here/"build.sh")], check=True)


def batch(folder, cmd):
    subprocess.run(["/usr/bin/ssh", "-T", *tr["SSH"], "igarape-gpu", f"cd /d {folder} && {cmd}"], check=True)


def run(job):
    subprocess.run(["bash", str(here/"build.sh")], check=True)
    dx = Path("target/windows-link", job)
    dx.mkdir(parents=True)
    subprocess.run(["bash", "-ec", '. tools/gpu/stage-dxc.sh; stage_dxc "$1"', "bash", str(dx)], check=True)
    ready = subprocess.check_output(["tools/gpu/windows-store.sh", "check", "4096"], text=True)
    require(ready.strip() == "READY", "storage")
    dst = tr["BASE"] + "experiments/" + job
    shutil.copyfile(d/"underwater.hlsl", dx/"underwater.hlsl")
    tr["sftp"](dx, ["mkdir /"+dst, "cd /"+dst, "put dxc.exe", "put dxcompiler.dll", "put dxil.dll", "put underwater.hlsl"])
    batch(dst, r".\dxc.exe -T ps_6_5 -E refractWater -O3 -HV 2018 -Fo underwater.dxil underwater.hlsl")
    tr["sftp"](dx, ["get /"+dst+"/underwater.dxil"])
    shutil.copyfile(dx/"underwater.dxil", lab/"assets/shore/dxr/underwater.dxil")
    subprocess.run(["bash", str(here/"build.sh")], check=True)
    require((dx/"underwater.hlsl").read_bytes() == (d/"underwater.hlsl").read_bytes(), "shader changed")
    shutil.copyfile(d/"build/x86_64-pc-windows-gnu/release/asase.exe", dx/"Audit.exe")
    lines = ["@echo off", "setlocal", "set IGARAPE_QUALITY_HIGH=1"]
    for s in scenes:
        shutil.copyfile(Path("scenes/shore-input",s+".scene"), dx/(s+".scene"))
        lines += ["echo "+s, f"Audit.exe --observe {s}.scene {s} > {s}.csv || exit /b 1"]
    (dx/"audit.cmd").write_bytes(("\r\n".join(lines)+"\r\n").encode())
    tr["sftp"](dx, ["cd /"+dst, "put Audit.exe", "put audit.cmd"]+["put "+s+".scene" for s in scenes])
    batch(dst, "audit.cmd")


def fetch(job):
    root = d/job
    root.mkdir(exist_ok=True)
    meta = []
    keep = []
    for s in scenes:
        keep.extend([s+".csv", s+"/render.txt", s+"/device.txt"])
        meta.extend([s+"/"+name for name in [*obs["TRACES"], "input.scene"]])
        for line in Path("scenes/shore-input",s+".scene").read_text().splitlines():
            if line.endswith(" mark"):
                name = f"{s}/{int(line.split()[0]):04}.png"
                keep.append(name)
                meta.append(name[:-4]+"-repeat.png")
                keep.extend(name[:-4]+"-"+tag+".png" for tag in tags[1:])
    obs["retrieve"](root, "experiments/"+job+"/", "audit", keep+meta, keep)
    files = json.loads((root/"files-audit.json").read_text())
    for name in meta:
        if name.endswith("-repeat.png"):
            require(files[name]["sha256"] == files[name.replace("-repeat.png", ".png")]["sha256"], name)


if __name__ == "__main__":
    if sys.argv[1:] == ["prepare"]:
        prepare()
    else:
        action, job = sys.argv[1:]
        require(re.fullmatch("Reuse-[a-zA-Z0-9_-]+", job), "job")
        {"run": run, "fetch": fetch}[action](job)
