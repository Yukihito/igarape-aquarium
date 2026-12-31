"""Compare only primary scene MSAA, with a fixed 1080p 4x reflection."""
import argparse
import csv
import json
import math
from pathlib import Path
import re
import sys
import subprocess

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import TRACES, ffmpeg, require, restore_files, retrieve, stats, transfer, write_csv

SAMPLES = (2, 4, 8)
TICKS = (20, 90, 165)
CROPS = {"leaf": (768, 496), "feeler": (2192, 1216), "fin": (1536, 1232)}
W, H = 512, 288
FRAMES = 180


def fetch(root, kind, trial):
    names, get = [], []
    for n in SAMPLES:
        folder = f"{kind}-{trial}-{n}"
        files = ["device.txt", "render.txt", "frames.csv"]
        if trial == "clip":
            files += [f"{t:04}.png" for t in TICKS] + ["wire.bgra"]
        else:
            names.append(folder + "/0020.png")
        names.extend(folder + "/" + f for f in (*TRACES, "input.scene"))
        get.append(folder + ".csv")
        get.extend(folder + "/" + f for f in files)
    retrieve(root, "experiments/" + root.name + "/", kind + "-" + trial, names + get, get)


def read_run(root, kind, trial, n):
    tag = f"{kind}-{trial}-{n}"
    folder = root / tag
    device = (folder / "device.txt").read_text().strip()
    target = f"3840x2160 / MSAA {n} / mirror 4"
    require(device.startswith(target + " / NVIDIA GeForce RTX 4070 Ti SUPER / Direct3D 12"), device)
    config = (folder / "render.txt").read_text()
    clip = " CLIP_" + kind.upper() if trial == "clip" else ""
    flags = f"diagnostics=GPU_STAGES MIRROR_1080 MSAA_{n}{clip}\n"
    require(flags in config and "target=" + target in config, config)
    with (root / (tag + ".csv")).open() as f:
        raw = list(csv.reader(f))
    mirror, = [r for r in raw if r and r[0] == "mirror"]
    require(mirror[1:5] == ["1920", "1080", "4", "4"], mirror)
    layout, = [r for r in raw if r and r[0] == "scene"]
    require(int(layout[1]) == n, layout)
    times = [r[1:] for r in raw if r and r[0] == "passes"]
    header = times.pop(0)
    with (folder / "frames.csv").open() as f:
        ticks = list(csv.DictReader(f))
    require(len(ticks) == len(times) == FRAMES, tag)
    rows = []
    for i, (frame, groups) in enumerate(zip(ticks, times)):
        require(int(frame["tick"]) == i and int(frame["warmup"]) == int(i < 24), frame)
        gpu = float(frame["gpu_ms"])
        stages = dict(zip(header, map(float, groups), strict=True))
        require(all(math.isfinite(t) and t >= 0 for t in stages.values())
                and stages["resolve"] > 0 and abs(sum(stages.values()) - gpu) < .00001, tag)
        if i >= 24:
            rows.append(dict(scene=kind, trial=trial, msaa=n, tick=i, gpu_ms=gpu,
                             road=int(frame["road_reused"]), **stages))
    return rows, tuple(map(int, layout[2:])), re.sub("input=.*\n", "", config.replace(flags,"").replace(target,""))


def timing(root):
    hashes, sizes, runs = {}, {}, []
    for kind in CROPS:
        for trial in ("clip", "1", "2", "3"):
            table = json.loads((root / f"files-{kind}-{trial}.json").read_text())
            tape = root / (kind + ("-clip" if trial == "clip" else "") + ".scene")
            for n in SAMPLES:
                tag = f"{kind}-{trial}-{n}"
                def sha(name):
                    return table[tag + "/" + name]["sha256"]
                require(sha("input.scene") == transfer["digest"](tape), tag)
                for trace in TRACES:
                    require(hashes.setdefault((kind, trace), sha(trace)) == sha(trace), (tag,trace))
                require(hashes.setdefault((kind,n), sha("0020.png")) == sha("0020.png"), tag)
                rows, size, effective = read_run(root, kind, trial, n)
                require(sizes.setdefault(n, size) == size and hashes.setdefault("config", effective) == effective, tag)
                require(hashes.setdefault(kind, [r["road"] for r in rows]) == [r["road"] for r in rows], tag)
                if trial != "clip":
                    runs.extend(rows)
    write_csv(root / "samples.csv", runs)
    results = []
    for kind in CROPS:
        for n in SAMPLES:
            for trial in ["1","2","3","all"]:
                rows = [r for r in runs if r["scene"] == kind and r["msaa"] == n
                        and (trial == "all" or trial == r["trial"])]
                result = dict(scene=kind, msaa=n, trial=trial, frames=len(rows),
                              color_bytes=sizes[n][0], depth_bytes=sizes[n][1],
                              reused=sum(r["road"] for r in rows))
                for key in ("gpu_ms", "street", "pavement", "detail", "resolve", "mirror", "film"):
                    result[key+"_p50"], result[key+"_p95"] = stats([r[key] for r in rows])
                result["over60"] = sum(r["gpu_ms"] > 1000/60 for r in rows)
                results.append(result)
    write_csv(root / "summary.csv", results)
    print(len(runs), "GPU frames, repeat hashes and scene traces OK")


def images(root):
    # Inspect original, lossless pixels. The video is just a viewing aid.
    stills, motion, steps = [], [], []
    for kind, (x, y) in CROPS.items():
        frames, videos, inputs = {}, [], []
        for n in SAMPLES:
            folder = root / f"{kind}-clip-{n}"
            raw = folder / "wire.bgra"
            require(raw.stat().st_size == W*H*4*FRAMES, raw)
            with raw.open("rb") as f:
                for tick in TICKS:
                    f.seek(tick*W*H*4)
                    frame = f.read(W*H*4)
                    img = folder / f"{tick:04}.png"
                    pixels = ffmpeg("-i",img,"-vf",f"crop={W}:{H}:{x}:{y}",
                                    "-pix_fmt","bgra","-f","rawvideo","-")
                    require(pixels == frame, img)
                    frames[n,tick] = frame
            videos.append(raw)
            inputs.extend(["-f","rawvideo","-pixel_format","bgra","-video_size",f"{W}x{H}",
                           "-framerate","60","-i",raw])
        ffmpeg(*inputs,"-filter_complex","[0:v][1:v][2:v]hstack=3",
               "-frames:v","1",root/f"{kind}-poster.png")
        for tick in TICKS:
            for a, b in ((2,4),(4,8),(2,8)):
                delta = bytes(abs(i-j) for i,j in zip(frames[a,tick],frames[b,tick]))
                require(not any(delta[3::4]), "alpha changed")
                count = sum(max(delta[i:i+3]) >= 8 for i in range(0,len(delta),4))
                stills.append(dict(scene=kind, tick=tick, left=a, right=b,
                                   rgb_mae=round(sum(delta)/(3*W*H),5),
                                   max_delta=max(delta), pct_delta8=round(count*100/(W*H),4)))
        # Compare *changes* frame to frame. Sample the same regular grid
        # for all settings. This isn't optical flow or a flicker score.
        with videos[0].open("rb") as a, videos[1].open("rb") as b, videos[2].open("rb") as c:
            for t in range(FRAMES):
                current = []
                for f in (a,b,c):
                    block = f.read(W*H*4)
                    luminance = []
                    for row in range(1,H,3):
                        start = 4*W*row+4
                        end = 4*W*(row+1)
                        luminance.extend((54*r+183*g+19*z) for z,g,r in zip(
                            block[start:end:12],block[start+1:end:12],block[start+2:end:12]))
                    current.append(luminance)
                if t:
                    diffs = [[x-y for x,y in zip(new,old)] for new,old in zip(current,previous)]
                    for n, d in zip(SAMPLES, diffs):
                        steps.append(dict(scene=kind, tick=t, msaa=n,
                                          rms=round(math.sqrt(sum(v*v for v in d)/len(d))/256,5),
                                          pct16=round(sum(abs(v) >= 16*256 for v in d)*100/len(d),6),
                                          pct32=round(sum(abs(v) >= 32*256 for v in d)*100/len(d),6)))
                    for i,j in ((0,1),(1,2),(0,2)):
                        error = sum(abs(x-y) for x,y in zip(diffs[i],diffs[j]))
                        motion.append(dict(scene=kind, tick=t, left=SAMPLES[i], right=SAMPLES[j],
                                           delta_mae=round(error/(len(diffs[i])*256),6)))
                previous = current
        ffmpeg(*inputs,"-filter_complex","[0:v][1:v][2:v]hstack=3,scale=3072:576:flags=neighbor,format=yuv420p",
               "-c:v","libx264","-crf","9","-preset","fast","-movflags","+faststart",root/f"{kind}.mp4")
    write_csv(root / "difference.csv", stills)
    write_csv(root / "motion.csv", motion)
    write_csv(root / "steps.csv", steps)
    for n in SAMPLES:
        args, filters = [], []
        for i,(kind,(x,y)) in enumerate(CROPS.items()):
            t = 20 if kind == "leaf" else 90
            args.extend(["-i",root/f"{kind}-clip-{n}/{t:04}.png"])
            filters.append(f"[{i}:v]crop={W}:{H}:{x}:{y}[s{i}]")
        ffmpeg(*args,"-filter_complex",";".join(filters)+";[s0][s1][s2]vstack=3",
               "-frames:v","1",root/f"edges-{n}.png")
    ffmpeg("-i",root/"edges-2.png","-i",root/"edges-4.png","-i",root/"edges-8.png",
           "-filter_complex","hstack=3","-frames:v","1",root/"comparison.png")
    playlist = root / "clips.txt"
    playlist.write_text("".join(f"file '{kind}.mp4'\n" for kind in CROPS))
    ffmpeg("-f","concat","-i",playlist,"-c","copy","-movflags","+faststart",root/"edges.mp4")


def page(root):
    def table(file):
        with (root / file).open() as f:
            return list(csv.DictReader(f))

    rows = []
    steps = table("steps.csv")
    for r in table("summary.csv"):
        if r["trial"] != "all":
            continue
        key = r["scene"]
        require(key in CROPS, key)
        values = [float(v["pct32"]) for v in steps if v["scene"] == key and v["msaa"] == r["msaa"]]
        require(len(values) == FRAMES-1, key)
        row = {k: float(r[k]) for k in ("msaa","gpu_ms_p50","gpu_ms_p95","resolve_p50","detail_p50")}
        row.update(scene=key, memory=(int(r["color_bytes"])+int(r["depth_bytes"]))/1048576,
                   change=sum(values)/len(values))
        rows.append(row)
    template = Path(__file__).with_suffix(".html").read_text()
    (root / "index.html").write_text(template.replace("__DATA__", json.dumps(rows,allow_nan=False))
                                    .replace("__CROPS__", json.dumps(CROPS)))


def restore(name, dest):
    restore_files(Path("target/windows-link/MSAA-" + name), dest,
                  ["msaa-" + name, "msaa-" + name + "-motion"])
    page(dest)


def publish(name, root):
    command = ["tools/gallery.sh", "add"]
    meta = ["--settings", "4K　主画面 2×・4×・8× ／ 反射 1080p 4×",
            "--report", root/"index.html", "--revision", (root/"revision.txt").read_text().splitlines()[0][:12],
            "--command", "python3 -I -S -B tools/gpu/msaa-report.py " + name + " restore"]
    files = [root/"edges-4.png", root/"comparison.png", root/"revision.txt", root/"control/0020.png"]
    for pattern in ("*-poster.png","*.scene","files-*.json","*-clip-?/*.png","*-clip-?/render.txt"):
        files.extend(sorted(root.glob(pattern)))
    files.extend(root/f for f in ("summary.csv","samples.csv","difference.csv","motion.csv","steps.csv"))
    key = "msaa-" + name
    subprocess.run(command + [key,root/"edges-2.png",root/"edges-8.png",
                   "--labels","2×　現行","8×","--title","02　葉先、触角、ヒレの輪郭",
                   "--note","上から木の葉、三葉虫の触角、アノマロカリスのヒレ。比較ページでは4倍と強調差分も確認できます。",
                   *meta,"--attach",*files], check=True)
    subprocess.run(command + [key+"-motion",root/"edges.mp4","--title","02　輪郭の揺れを追う",
                   "--labels","左から 2×・4×・8×","--note","同じ3秒を横に並べ、木の葉、触角、ヒレの順に再生。",
                   *meta,"--attach",*(root/f"{k}.mp4" for k in CROPS)], check=True)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("name")
    p.add_argument("action",choices=["fetch","report","restore","publish"])
    args = p.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+", args.name), "invalid job")
    root = Path("target/windows-link/MSAA-" + args.name)
    if args.action == "restore":
        restore(args.name, root)
        return
    if args.action == "publish":
        publish(args.name, root)
        return
    if args.action == "fetch":
        selected = ["control/0020.png","control/device.txt","control/render.txt","control.csv"]
        retrieve(root, "experiments/" + root.name + "/", "control", selected, selected)
        for trial in ("clip", "1", "2", "3"):
            for kind in CROPS:
                fetch(root, kind, trial)
    timing(root)
    if args.action == "report":
        images(root)
        page(root)


if __name__ == "__main__":
    main()
