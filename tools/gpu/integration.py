"""Audit the Asase GPU integration against the two builds, without changing the running app."""
import argparse
import csv
import json
import math
from pathlib import Path
import runpy
import shutil
import subprocess

obs = runpy.run_path(str(Path(__file__).with_name("observation.py")))
require, transfer = obs["require"], obs["transfer"]
views = {
    "road": "asase 5 0 24 336\n0 look 147 -102\n1 keys 8\n20 mark\n120 mark\n225 mark\n",
    "bank": Path("scenes/shore-input/bank.scene").read_text(),
    "rise": "asase 1 17.6 24 240\n0 previous\n0 look -70 10\n20 mark\n95 mark\n145 mark\n231 mark\n",
    "escape": "asase 1 17.25 24 156\n0 look 13 120\n0 zoom -0.30\n20 mark\n45 tap 0 0\n90 mark\n165 mark\n",
    "legs": "asase 2 9.35 24 156\n0 look -152 37\n0 zoom -0.14\n20 mark\n90 mark\n165 mark\n",
    "canopy": "asase 0 10 24 156\n20 mark\n90 mark\n165 mark\n",
}
crops = {"canopy": ("CLIP_CANOPY", 1392, 216, 512, 288),
         "escape": ("CLIP_PLUME", 768, 1248, 512, 288),
         "rise": ("CLIP_RISE", 928, 792, 1024, 576)}
settings = {"start": ["MSAA_2", "MIRROR_1080"], "normal": ["QUALITY_NORMAL"],
            "high": ["QUALITY_HIGH"], "raster": ["QUALITY_HIGH", "NO_DXR"]}


def markers(scene):
    return [int(line.split()[0]) for line in views[scene].splitlines() if line.endswith(" mark")]


def modes(scene, clips=False):
    if clips:
        return ["start", "high"] if scene in crops else []
    variants = ["start", "normal", "high"]
    if scene in ("bank", "rise"):
        variants.append("raster")
    return variants[::-1] if list(views).index(scene) % 2 else variants


def inputs(root):
    for scene, script in views.items():
        path = root/(scene+".scene")
        if not path.exists():
            path.write_text(script)
        require(path.read_text() == script, scene)


def windows(root, job, clips):
    ready = subprocess.check_output(["tools/gpu/windows-store.sh", "check", "6144"], text=True)
    require(ready.strip() == "READY", "Windows disk unavailable")
    inputs(root)
    work = root/job
    work.mkdir()
    for version, base in [("start", root/"start"), ("end", Path("."))]:
        shutil.copyfile(base/"target/x86_64-pc-windows-gnu/release/asase.exe", work/(version+".exe"))
    lines = ["@echo off", "set IGARAPE_GPU_STAGES=1"]
    for scene in views:
        for mode in modes(scene, clips):
            tag = scene + "-" + mode
            lines += ["echo " + tag, "setlocal"]
            for flag in settings[mode] + ([crops[scene][0]] if clips else []):
                lines.append(f"set IGARAPE_{flag}=1")
            exe = "start" if mode == "start" else "end"
            lines += [f"{exe}.exe --observe {scene}.scene {tag} > {tag}.csv || exit /b 1", "endlocal"]
    (work/"run.cmd").write_bytes(("\r\n".join(lines)+"\r\n").encode("ascii"))
    dst = transfer["BASE"]+"experiments/"+job
    transfer["sftp"](work, ["mkdir /"+dst, "cd /"+dst, "put start.exe", "put end.exe",
                            "put run.cmd", *[f"put ../{s}.scene" for s in views]])
    subprocess.run(["/usr/bin/ssh", "-T", *transfer["SSH"], "igarape-gpu",
                    "cd /d " + dst.replace("/", "\\") + " && run.cmd"], check=True)


def mac(root):
    inputs(root)
    for i, scene in enumerate(views):
        for mode in (["start", "end"] if i % 2 == 0 else ["end", "start"]):
            folder = root/f"mac-{scene}-{mode}"
            exe = (root/"start" if mode == "start" else Path("."))/"target/release/asase"
            print(folder, flush=True)
            subprocess.run([exe, "--observe", root/(scene+".scene"), folder], check=True)


def mac_movie(root):
    events = [line for line in views["escape"].splitlines()[1:] if not line.endswith("mark")]
    events.extend(f"{i} mark" for i in range(0, 180, 2))
    script = root/"movie.scene"
    script.write_text(views["escape"].splitlines()[0]+"\n"+"\n".join(
        sorted(events, key=lambda line: int(line.split()[0])))+"\n")
    inputs = []
    for mode in ("start", "end"):
        exe = (root/"start" if mode == "start" else Path("."))/"target/release/asase"
        folder = root/("movie-"+mode)
        stills = root/f"mac-escape-{mode}"
        subprocess.run([exe, "--observe", script, folder], check=True)
        for name in (*obs["TRACES"], "0020.png", "0090.png"):
            require(transfer["digest"](folder/name) == transfer["digest"](stills/name), name)
        require(sorted(f.stem for f in folder.glob("*.png")) == [f"{i:04}" for i in range(0, 180, 2)], mode)
        inputs.extend(["-framerate", "30", "-pattern_type", "glob", "-i", str(folder/"*.png")])
    obs["ffmpeg"](*inputs, "-filter_complex",
                  "[0]scale=1152:648:flags=lanczos[a];[1]scale=1152:648:flags=lanczos[b];[a][b]hstack,format=yuv420p",
                  "-c:v", "libx264", "-preset", "fast", "-crf", "13", "-movflags", "+faststart", str(root/"mac.mp4"))


def fetch(root, job, clips):
    work = root/job
    for scene in views:
        names, logs = [], []
        for mode in modes(scene, clips):
            tag = scene+"-"+mode
            names += [tag+"/"+name for name in ("render.txt", "frames.csv", "device.txt")]
            names.append(tag+".csv")
            for field in (*obs["TRACES"], "input.scene"):
                group = names if not clips and mode == "normal" and field in ("camera.csv", "animals.csv", "pose.csv") else logs
                group.append(tag+"/"+field)
            png = [f"{tag}/{t:04}.png" for t in markers(scene)]
            if clips:
                names.append(tag+"/wire.bgra")
                logs.extend(png)
            else:
                names.extend(png)
        if names:
            obs["retrieve"](work, "experiments/"+job+"/", scene, names+logs, names)


def timing(folder, scene):
    with (folder/"frames.csv").open() as f:
        frames = list(csv.DictReader(f))
    header = next(line for line in views[scene].splitlines() if line.startswith("asase "))
    warm, count = map(int, header.split()[-2:])
    require(len(frames) == warm+count and all(
        i == int(row["tick"]) and int(row["warmup"]) == int(i < warm)
        and 0 < float(row["gpu_ms"]) < float("inf") for i, row in enumerate(frames)), folder)
    shots = markers(scene)
    times = [float(row["gpu_ms"]) for i, row in enumerate(frames) if i >= warm
             and all(not tick <= i <= tick+2 for tick in shots)]
    median, p95 = obs["stats"](times)
    return dict(scene=scene, tag=folder.name, samples=len(times), median=median, p95=p95,
                over60=sum(ms > 1000/60 for ms in times), thermal=max(int(r["thermal"]) for r in frames))


def positions(mac, win, scene, files):
    # Both machines use metres. Read numeric positions separately from
    # opaque pose/rig checksums: small float differences change those hashes.
    for category in ("camera", "animals", "pose"):
        name = category + ".csv"
        expected = files[f"{scene}-normal/{name}"]
        other = win/(scene+"-normal")/name
        if not other.is_file():
            other = mac/name
        transfer["check"](other, expected)
        maximum, at = 0., ""
        with (mac/name).open() as a, other.open() as b:
            for left, right in zip(csv.DictReader(a), csv.DictReader(b), strict=True):
                for key in ("tick", "subject", "state", "feeding", "id"):
                    require(left.get(key) == right.get(key), (scene, category, key))
                require(bool(left["x"]) == bool(right["x"]), scene)
                if not left["x"]:
                    continue
                error = math.dist([float(left[k]) for k in "xyz"], [float(right[k]) for k in "xyz"])
                if maximum < error:
                    maximum = error
                    at = left.get("subject", left.get("id", "camera"))+"@"+left["tick"]
        yield dict(scene=scene, category=category, max_mm=round(maximum*1000, 7), at=at)


def report(root, trial):
    win = root/("Final-"+trial)
    clips = root/("FinalClip-"+trial)
    times, motion = [], []
    for scene in views:
        files = json.loads((win/f"files-{scene}.json").read_text())
        source = transfer["digest"](root/(scene+".scene"))
        for mode in ("start", "end"):
            mac = root/f"mac-{scene}-{mode}"
            require(transfer["digest"](mac/"input.scene") == source, mac)
            require("2304x1296 / MSAA 2" in (mac/"device.txt").read_text(), mac)
            for trace in obs["TRACES"]:
                require(transfer["digest"](mac/trace) ==
                        transfer["digest"](root/f"mac-{scene}-start"/trace), trace)
            times.append(timing(mac, scene))
        for mode in modes(scene):
            tag = scene+"-"+mode
            folder = win/tag
            for name in ["render.txt", "device.txt", "frames.csv", *(f"{t:04}.png" for t in markers(scene))]:
                transfer["check"](folder/name, files[tag+"/"+name])
            require(files[tag+"/input.scene"]["sha256"] == source, tag)
            for trace in obs["TRACES"]:
                require(files[tag+"/"+trace]["sha256"] ==
                        files[scene+"-start/"+trace]["sha256"], tag+" "+trace)
            flags = dict(line.split("=", 1) for line in (folder/"render.txt").read_text().splitlines())
            keys = flags["diagnostics"].split()
            high = mode in ("high", "raster")
            require(flags["target"] == f"3840x2160 / MSAA {4 if high else 2} / mirror 4"
                    and ("SOLAR_DISC" in keys) == high and ("SUN_2" in keys) == high
                    and all((k in keys) == (mode == "high") for k in ["WATER_DXR", "SHORE_DXR"]), tag)
            times.append(timing(folder, scene))
        motion.extend(positions(mac, win, scene, files))
        for field in ("selection.csv", "effects.csv"):
            transfer["check"](mac/field, files[scene+"-normal/"+field])
        if scene in crops:
            clip_movie(root, clips, win, scene, files)
    obs["write_csv"](root/"timing.csv", times)
    obs["write_csv"](root/"motion.csv", motion)


def clip_movie(root, clips, win, scene, files):
    raw = json.loads((clips/f"files-{scene}.json").read_text())
    _, x, y, w, h = crops[scene]
    inputs = []
    size = 4*w*h
    for mode in modes(scene, True):
        tag = scene+"-"+mode
        for key in ("input.scene", *obs["TRACES"], *(f"{t:04}.png" for t in markers(scene))):
            require(files[tag+"/"+key]["sha256"] == raw[tag+"/"+key]["sha256"], tag+" "+key)
        path = clips/tag/"wire.bgra"
        transfer["check"](path, raw[tag+"/wire.bgra"])
        with (win/tag/"frames.csv").open() as f:
            require(path.stat().st_size == size*len(list(csv.DictReader(f))), tag)
        with path.open("rb") as stream:
            for t in markers(scene):
                stream.seek(size*t)
                pixels = obs["ffmpeg"]("-i", str(win/tag/f"{t:04}.png"), "-vf",
                                       f"crop={w}:{h}:{x}:{y},format=bgra", "-f", "rawvideo", "-")
                require(stream.read(size) == pixels, (tag, t))
        inputs.extend(["-f", "rawvideo", "-pixel_format", "bgra", "-video_size", f"{w}x{h}",
                       "-framerate", "60", "-i", str(path)])
    obs["ffmpeg"](*inputs, "-filter_complex", "hstack,format=yuv420p", "-c:v", "libx264",
                  "-crf", "11", "-movflags", "+faststart", str(root/(scene+".mp4")))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=["mac", "movie", "windows", "fetch", "report"])
    parser.add_argument("--trial", default="12")
    parser.add_argument("--clips", action="store_true")
    args = parser.parse_args()
    require(args.trial.isascii() and args.trial.isalnum(), "invalid trial")
    root = Path("target/return-final"+args.trial)
    job = ("FinalClip-" if args.clips else "Final-")+args.trial
    if args.action == "report":
        report(root, args.trial)
    elif args.action == "movie":
        mac_movie(root)
    elif args.action == "mac":
        mac(root)
    elif args.action == "windows":
        windows(root, job, args.clips)
    else:
        fetch(root, job, args.clips)
