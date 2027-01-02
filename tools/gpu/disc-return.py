"""Compare the shipped 4K High pair and a matched 16-ray reference on Windows."""
import argparse
import csv
import json
from pathlib import Path
import runpy
import shutil
import subprocess

obs = runpy.run_path(str(Path(__file__).with_name("observation.py")))
transfer = obs["transfer"]
require = obs["require"]
scenes = {
    "canopy": "0 10 24 156\n",
    "walk": "2 16 24 156\n0 look -152 37\n0 zoom -0.14\n",
    "legs": "13 16 24 156\n",
    "body": "1 22.4 24 156\n0 look -130 118\n0 zoom 0.06\n",
}


def cases(reference, index):
    if reference:
        # The experimental ray pass needs MSAA 2 and a 1080p mirror.
        for name, settings in [("fixed", ["SUN_2"]), ("disc", ["SUN_2", "SOLAR_DISC"]),
                               ("ray", ["PEN_16"])]:
            yield name, ["MSAA_2", "MIRROR_1080", *settings], False
        return
    pair = [("old", ["FIXED_SHADOW"]), ("new", [])]
    for clip in [False, True]:
        for name, settings in (reversed(pair) if index % 2 else pair):
            yield name + ("-clip" if clip else ""), ["QUALITY_HIGH", *settings], clip


def launch(root, executable, reference):
    require(executable.is_file() and executable.suffix.lower() == ".exe" and
            executable.resolve().is_relative_to(Path("target").resolve()), "use a local build in target")
    ready = subprocess.check_output(["tools/gpu/windows-store.sh", "check", "4096"], text=True)
    require(ready.strip() == "READY", "Windows disk unavailable")
    root.mkdir(parents=True)
    shutil.copyfile(executable, root / "Asase.exe")
    lines = ["@echo off", "set IGARAPE_GPU_STAGES=1"]
    for index, (scene, script) in enumerate(scenes.items()):
        scene_file = scene + ".scene"
        (root / scene_file).write_text("asase " + script + "20 mark\n90 mark\n165 mark\n")
        for key, flags, clip in cases(reference, index):
            tag = f"{scene}-{key}"
            if clip:
                flags.append("CLIP_" + ("LEGS" if scene == "walk" else scene.upper()))
            lines.extend(["echo " + tag, "setlocal"])
            lines.extend(f"set IGARAPE_{k}=1" for k in flags)
            lines.extend([f"Asase.exe --observe {scene_file} {tag} > {tag}.csv || exit /b 1", "endlocal"])
    (root / "run.cmd").write_bytes(("\r\n".join(lines)+"\r\n").encode())
    dst = transfer["BASE"] + "experiments/" + root.name
    transfer["sftp"](root, ["mkdir /"+dst, "cd /"+dst, "put Asase.exe", "put run.cmd", "put *.scene"])
    subprocess.run(["/usr/bin/ssh", "-T", *transfer["SSH"], "igarape-gpu",
                    "cd /d " + dst.replace("/", "\\") + " && run.cmd"], check=True)


def fetch(root, reference):
    for index, scene in enumerate(scenes):
        get, check = [], []
        tags = []
        for key, flags, clip in cases(reference, index):
            tag = f"{scene}-{key}"
            tags.append(tag)
            get.extend(tag+"/"+f for f in ["render.txt", "device.txt", "frames.csv",
                                           "0020.png", "0090.png", "0165.png"])
            if clip:
                get.append(tag+"/wire.bgra")
            check.extend(tag+"/"+f for f in (*obs["TRACES"], "input.scene"))
        obs["retrieve"](root, "experiments/"+root.name+"/", scene, get+check, get)
        data = json.loads((root / f"files-{scene}.json").read_text())
        for key in (*obs["TRACES"], "input.scene"):
            require(len({data[tag+"/"+key]["sha256"] for tag in tags}) == 1, scene+" "+key)
        for tag in tags:
            folder = root/tag
            if tag.endswith("-clip"):
                for key in ["0020.png", "0090.png", "0165.png"]:
                    require(data[tag+"/"+key]["sha256"] == data[tag[:-5]+"/"+key]["sha256"], tag+" "+key)
                continue
            print(measure(folder, tag[len(scene)+1:], data, scene), flush=True)


crops = {"canopy": (1392, 216), "walk": (2056, 1056),
         "legs": (2056, 1056), "body": (1064, 1816)}
ticks = (20, 90, 165)


def measure(folder, key, manifest, scene):
    expected = manifest[folder.name+"/input.scene"]["sha256"]
    require(transfer["digest"](folder.parent/(scene+".scene")) == expected, scene)
    for file in ("render.txt", "frames.csv", "device.txt", *(f"{t:04}.png" for t in ticks)):
        transfer["check"](folder/file, manifest[folder.name+"/"+file])
    device = (folder/"device.txt").read_text()
    msaa = 4 if key in ("old", "new") else 2
    require(device.startswith(f"3840x2160 / MSAA {msaa} / mirror 4 / NVIDIA GeForce RTX 4070 Ti SUPER"), device)
    render = dict(line.split("=", 1) for line in (folder/"render.txt").read_text().splitlines())
    flags = render["diagnostics"].split()
    require(("SOLAR_DISC" in flags) == (key in ("disc", "new")) and
            ("SUN_2" in flags) == (key != "ray") and
            ("PEN_16" in flags) == (key == "ray") and
            ("SHORE_DXR" in flags) == (msaa == 4), flags)
    with (folder/"frames.csv").open() as f:
        rows = list(csv.DictReader(f))
    require(len(rows) == 180 and all(int(r["tick"]) == i and int(r["warmup"]) == int(i < 24)
            and 0 < float(r["gpu_ms"]) < float("inf") for i, r in enumerate(rows)), folder)
    times = [float(r["gpu_ms"]) for i, r in enumerate(rows) if i >= 24
             and all(not t <= i <= t+2 for t in ticks)]
    median, p95 = obs["stats"](times)
    return dict(scene=scene, mode=key, n=len(times), median=median, p95=p95)


def pair_movie(root, scene, out):
    args = []
    for key in ["old", "new"]:
        path = root/(scene+"-"+key+"-clip")/"wire.bgra"
        require(path.stat().st_size == 512*288*4*180, path)
        x, y = crops[scene]
        with path.open("rb") as f:
            for t in ticks:
                f.seek(512*288*4*t)
                original = root/(scene+"-"+key)/f"{t:04}.png"
                raw = obs["ffmpeg"]("-i", str(original), "-vf", f"crop=512:288:{x}:{y},format=bgra",
                                    "-f", "rawvideo", "-")
                require(raw == f.read(len(raw)), original)
        args.extend(["-f", "rawvideo", "-pixel_format", "bgra", "-video_size", "512x288",
                     "-framerate", "60", "-i", str(path)])
    obs["ffmpeg"](*args, "-filter_complex", "hstack,format=yuv420p", "-c:v", "libx264",
                  "-crf", "10", "-movflags", "+faststart", str(out/(scene+".mp4")))


def report(trial):
    root = Path("target/windows-link", "Disc-"+trial)
    ref = root.with_name("DiscRef-"+trial)
    out = Path("target", "return-disc"+trial)
    out.mkdir(exist_ok=True)
    timing, errors = [], []
    for scene, (x, y) in crops.items():
        expected = {}
        for parent, keys in [(root, ("old", "new")), (ref, ("fixed", "disc", "ray"))]:
            files = json.loads((parent/f"files-{scene}.json").read_text())
            if parent == root:
                for key in keys:
                    for tick in ticks:
                        name = f"{scene}-{key}"
                        png = f"/{tick:04}.png"
                        require(files[name+png]["sha256"] == files[name+"-clip"+png]["sha256"], name)
                    transfer["check"](root/(name+"-clip")/"wire.bgra", files[name+"-clip/wire.bgra"])
            for key in keys:
                folder = parent/(scene+"-"+key)
                for field in (*obs["TRACES"], "input.scene"):
                    sha = files[folder.name+"/"+field]["sha256"]
                    require(expected.setdefault(field,sha) == sha, folder.name+"/"+field)
                timing.append(measure(folder, key, files, scene))
                dest = out/folder.name
                dest.mkdir(exist_ok=True)
                for t in ticks:
                    src = folder/f"{t:04}.png"
                    if not (dest/src.name).exists():
                        (dest/src.name).hardlink_to(src)
                    transfer["check"](dest/src.name, files[folder.name+"/"+src.name])
        pair_movie(root, scene, out)
        for t in ticks:
            # Mean absolute difference in 8-bit display RGB over the whole fixed crop.
            def pixels(key):
                return obs["ffmpeg"]("-i", str(ref/(scene+"-"+key)/f"{t:04}.png"),
                                     "-vf", f"crop=512:288:{x}:{y},format=rgb24", "-f", "rawvideo", "-")
            ray = pixels("ray")
            for key in ("fixed", "disc"):
                diff = sum(abs(a-b) for a, b in zip(ray, pixels(key), strict=True))
                errors.append(dict(scene=scene, tick=t, mode=key, mae=round(diff/len(ray), 5)))
    obs["write_csv"](out/"timing.csv", timing)
    obs["write_csv"](out/"error.csv", errors)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("id")
    parser.add_argument("--reference", action="store_true")
    parser.add_argument("--exe", type=Path, help="start fresh run before retrieving")
    parser.add_argument("--report", action="store_true", help="verify both trials and make local comparisons")
    args = parser.parse_args()
    require(args.id.isascii() and args.id.isalnum(), "invalid trial")
    root = Path("target/windows-link", ("DiscRef-" if args.reference else "Disc-") + args.id)
    if args.report:
        report(args.id)
        raise SystemExit
    if args.exe:
        launch(root, args.exe, args.reference)
    fetch(root, args.reference)
