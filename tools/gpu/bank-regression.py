"""Run from the repo root. Each run creates a fresh Windows experiment."""
import argparse
import csv
import json
from pathlib import Path
import re
import runpy
import subprocess

TOOLS = Path(__file__).resolve().parent
obs = runpy.run_path(str(TOOLS / "observation.py"))
transfer = obs["transfer"]
require = obs["require"]
SCENES = ("bank", "hill", "litter")
PRESETS = {
    "normal": ["QUALITY_NORMAL"],
    "high": ["QUALITY_HIGH"],
    "fallback": ["QUALITY_HIGH", "NO_DXR"],
    "refract": ["QUALITY_HIGH", "NO_SHORE_DXR"],
}


def scene(name):
    return Path("scenes/shore-input", name + ".scene")


def marks(name):
    return [int(s.split()[0]) for s in scene(name).read_text().splitlines()
            if s.endswith(" mark")]


def jobs():
    for name in SCENES:
        for preset in PRESETS:
            yield name, preset, name + "-" + preset


def run(root, job, exe):
    require(exe.is_file() and exe.resolve().is_relative_to(Path("target").resolve())
            and re.fullmatch(r"target/[A-Za-z0-9_./-]+[.]exe", str(exe)), str(exe))
    root.mkdir(parents=True, exist_ok=False)
    ready = subprocess.check_output(["tools/gpu/windows-store.sh", "check", "2048"], text=True)
    require(ready.strip() == "READY", "Windows storage")
    lines = ["@echo off", "setlocal"]
    for flag in sorted({key for flags in PRESETS.values() for key in flags}):
        lines.append(f"set IGARAPE_{flag}=")
    for name, preset, tag in jobs():
        lines += ["echo " + tag, "setlocal"]
        for flag in PRESETS[preset]:
            lines.append(f"set IGARAPE_{flag}=1")
        lines += [f"Asase.exe --observe {name}.scene {tag} > {tag}.csv || exit /b 1", "endlocal"]
    (root / "run.cmd").write_text("\r\n".join(lines) + "\r\n")
    dst = transfer["BASE"] + "experiments/" + job
    transfer["sftp"](".", ["mkdir /" + dst, "cd /" + dst, f"put {exe} Asase.exe",
                           f"put {root}/run.cmd", *[f"put {scene(name)}" for name in SCENES]])
    subprocess.run(["/usr/bin/ssh", "-T", *transfer["SSH"], "igarape-gpu",
                    "cd /d " + dst.replace("/", "\\") + " && run.cmd"], check=True)


def fetch(root, job, images):
    root.mkdir(exist_ok=True, parents=True)
    names, get = [], []
    for name, _, tag in jobs():
        get += [tag + "/render.txt", tag + "/frames.csv", tag + "/device.txt"]
        names.extend(tag + "/" + f for f in (*obs["TRACES"], "input.scene"))
        names.extend(f"{tag}/{k:04}.png" for k in marks(name))
    obs["retrieve"](root, "experiments/" + job + "/", "bank", names + get,
                    get + [n for n in names if images and n.endswith(".png")])


def mirror_upgrade(old, new):
    # Only this reordering of the local mirror program was reviewed. Keep
    # every other diagnostic, input, map and shader ID under strict comparison.
    before = "waterside_dxil=4104b6f033bd81dd"
    after = "waterside_dxil=e667e1bc7267bd37"
    return (before in old and "BANK_SURFACE" not in old and
            old.replace(before, after).replace("BANK_MENISCUS", "BANK_MENISCUS BANK_SURFACE") == new)


def review(root, base):
    files = json.loads((root / "files-bank.json").read_text())
    comparison = json.loads((base / "files-bank.json").read_text()) if base else {}
    rows, mismatches = [], []
    total = local = 0
    for name, preset, tag in jobs():
        for key in ("render.txt", "device.txt", "frames.csv"):
            transfer["check"](root / tag / key, files[tag + "/" + key])
        render = dict(s.split("=", 1) for s in (root / tag / "render.txt").read_text().splitlines())
        flags = set(render["diagnostics"].split())
        dxr = preset in ("high", "refract")
        high = preset != "normal"
        require({"BANK_CONTACT", "BANK_WAVES", "BANK_MENISCUS"} <= flags and
                ("WATERLINE" in flags) == dxr and ("WATER_DXR" in flags) == dxr and
                ("SHORE_DXR" in flags) == (preset == "high") and
                ("QUALITY_HIGH" in flags) == high and ("QUALITY_NORMAL" in flags) != high and
                render["target"] == f"3840x2160 / MSAA {4 if high else 2} / mirror 4", tag)
        for key in (*obs["TRACES"], "input.scene"):
            sha = files[tag + "/" + key]["sha256"]
            require(sha == files[name + "-normal/" + key]["sha256"], f"{tag} different {key}")
        require(files[tag + "/input.scene"]["sha256"] == transfer["digest"](scene(name)),
                f"{tag} input")
        header = next(s for s in scene(name).read_text().splitlines() if s.startswith("asase "))
        warm, count = map(int, header.split()[-2:])
        frames = list(csv.DictReader((root / tag / "frames.csv").read_text().splitlines()))
        require(len(frames) == warm + count and all(
            int(r["tick"]) == i and int(r["warmup"]) == int(i < warm) and
            0 < float(r["gpu_ms"]) < float("inf") for i, r in enumerate(frames)), tag + " frames")
        # Exclude warm-up, capture ticks and two ticks after each readback.
        shots = marks(name)
        samples = [float(r["gpu_ms"]) for i, r in enumerate(frames) if i >= warm and
                   all(not k <= i <= k + 2 for k in shots)]
        median, p95 = obs["stats"](samples)
        rows.append(dict(tag=tag, n=len(samples), median=median, p95=p95))
        for k in shots:
            path = f"{tag}/{k:04}.png"
            total += 1
            if (root / path).exists():
                transfer["check"](root / path, files[path])
                local += 1
            if base and files[path]["sha256"] != comparison[path]["sha256"]:
                mismatches.append(path)
        if base:
            for key in (*obs["TRACES"], "input.scene", "render.txt", "device.txt"):
                path = tag + "/" + key
                if files[path]["sha256"] == comparison[path]["sha256"]:
                    continue
                if key == "render.txt" and preset == "high":
                    transfer["check"](base / path, comparison[path])
                    if mirror_upgrade((base / path).read_text(), (root / path).read_text()):
                        print(tag, "local mirror v3 -> shared surface")
                        continue
                mismatches.append(path)
    obs["write_csv"](root / "gpu.csv", rows)
    if total and local == total:
        (root / "index.html").write_bytes(Path(__file__).with_suffix(".html").read_bytes())
    print(f"{len(rows)} observations, {total} frames, inputs and traces checked")
    if base:
        require(not mismatches, "Changed since baseline: " + ", ".join(mismatches))
        print("Inputs, traces, devices and PNGs match. Render conditions checked.")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("action", choices=("run", "fetch", "review"))
    parser.add_argument("job")
    parser.add_argument("--exe", type=Path, default=Path("target/x86_64-pc-windows-gnu/release/asase.exe"))
    parser.add_argument("--base", type=Path)
    parser.add_argument("--images", action="store_true")
    args = parser.parse_args()
    require(re.fullmatch(r"[A-Za-z0-9_-]+", args.job), "job")
    root = Path("target", args.job)
    if args.base:
        require(args.base.resolve() != root.resolve(), "same run")
    if args.action == "run":
        run(root, args.job, args.exe)
    if args.action != "review":
        fetch(root, args.job, args.images)
    review(root, args.base)


if __name__ == "__main__":
    main()
