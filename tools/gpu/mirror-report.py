"""Recover, verify and compare 4K wind replays per mirror size."""
import argparse
import csv
import json
import math
from pathlib import Path
import re
import runpy
import shutil
import statistics
import subprocess


transfer = runpy.run_path(str(Path(__file__).resolve().parents[1] / "gallery/transfer.py"))
HEIGHTS = (1080, 1620, 2160)
FRAMES = (20, 144, 251, 260, 335, 479, 540, 600, 660, 720, 779)
TRACES = ("camera.csv", "pose.csv", "animals.csv", "effects.csv", "selection.csv", "contact.csv")
WIDTH, HEIGHT = 512, 224


def require(condition, message):
    if not condition:
        raise ValueError(message)


def fetch(root, trial):
    # Hash the large behavioural traces on the GPU PC. Only transfer timings
    # and selected frames. All files remain available under the original job.
    prefix = f"experiments/{root.name}/" + ("extended/" if trial == "long" else "")
    names, get = [], []
    for h in HEIGHTS:
        folder = f"r{trial}-{h}"
        files = ["frames.csv", "device.txt", "render.txt"]
        if trial in ("clip", "long"):
            frames = FRAMES[:6] if trial == "clip" else FRAMES
            files += [f"{n:04}.png" for n in frames] + ["wire.bgra"]
        else:
            names.append(folder + "/0020.png")
        names.extend(folder + "/" + f for f in (*TRACES, "input.scene"))
        get.append(folder + ".csv")
        get.extend(folder + "/" + n for n in files)
    names += get
    manifest = root / f"files-{trial}.json"
    if not manifest.exists():
        info = transfer["inventory"]([prefix + n for n in names])
        data = dict(zip(names, info, strict=True))
        manifest.with_suffix(".tmp").write_text(json.dumps(data, indent=2))
        manifest.with_suffix(".tmp").rename(manifest)
    data = json.loads(manifest.read_text())
    require(set(data) == set(names), "incomplete file list")
    pending = {}
    for name in get:
        dst = root / name
        item = data[name]
        require(item["windows"] == prefix + name, "wrong job")
        if trial == "long" and not dst.exists():
            short = root / name.replace("rlong-", "rclip-")
            if short.exists() and name.endswith("wire.bgra"):
                part = root / (item["sha256"] + ".part")
                if not part.exists():
                    shutil.copyfile(short, part)
            elif short.exists() and transfer["digest"](short) == item["sha256"]:
                dst.parent.mkdir(exist_ok=True)
                dst.hardlink_to(short)
        if dst.exists():
            transfer["check"](dst, item)
        else:
            pending.setdefault(item["sha256"], []).append(dst)
    if pending:
        files = [(prefix + n, data[n]) for n in get if not (root / n).exists()]
        transfer["download"](root, files)
        for digest, paths in pending.items():
            part = root / (digest + ".part")
            for dst in paths:
                dst.parent.mkdir(exist_ok=True)
                dst.hardlink_to(part)
            part.unlink()


def stats(values):
    ordered = sorted(values)
    return [round(statistics.median(ordered), 5), round(ordered[math.ceil(.95*len(ordered))-1], 5)]


def write_csv(path, rows):
    with path.open("w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)


def read_trial(root, trial, h):
    label = f"r{trial}-{h}"
    output = root / label
    device = (output / "device.txt").read_text().strip()
    require(device.startswith("3840x2160 / MSAA 2 / mirror 4 / "), device)
    config = (output / "render.txt").read_text()
    clip = " MIRROR_CLIP" if trial in ("clip", "long") else ""
    flags = f"diagnostics=GPU_STAGES MIRROR_{h}{clip}\n"
    require(flags in config, config)
    with (root / (label+".csv")).open() as stream:
        raw = list(csv.reader(stream))
    layout, = [r for r in raw if r and r[0] == "mirror"]
    require(list(map(int, layout[1:5])) == [h*16//9, h, 4, 4], layout)
    stages = [r[1:] for r in raw if r and r[0] == "passes"]
    header = stages.pop(0)
    with (output / "frames.csv").open() as stream:
        ticks = list(csv.DictReader(stream))
    require(len(stages) == len(ticks) == (780 if trial == "long" else 480), label)
    data = []
    for i, (tick, times) in enumerate(zip(ticks, stages)):
        require(int(tick["tick"]) == i and int(tick["warmup"]) == int(i < 24), tick)
        gpu = float(tick["gpu_ms"])
        groups = dict(zip(header, map(float, times), strict=True))
        require(all(math.isfinite(t) and t >= 0 for t in groups.values())
                and groups["mirror"] > 0 and abs(sum(groups.values()) - gpu) < .00001, label)
        if i >= 24:
            data.append(dict(trial=trial, height=h, tick=i, gpu_ms=gpu, **groups))
    return data, int(layout[-1]), (device, re.sub("input=.*\n", "", config.replace(flags, "")))


def timing(root, include_clip):
    hashes, repeats, totals, memory = {}, {}, [], {}
    condition = None
    for trial in ["1", "2", "3"] + (["clip", "long"] if include_clip else []):
        table = json.loads((root / f"files-{trial}.json").read_text())
        tape = root / ("timing.scene" if trial.isdigit() else trial + ".scene")
        for h in HEIGHTS:
            def sha(name):
                return table[f"r{trial}-{h}/{name}"]["sha256"]
            require(sha("input.scene") == transfer["digest"](tape), "input mismatch")
            for trace in TRACES:
                require(sha(trace) == hashes.setdefault((trial == "long", trace), sha(trace)), trace)
            key = sha("0020.png")
            require(key == repeats.setdefault(h, key), f"same-scale frame differs: {trial} {h}")
            rows, size, effective = read_trial(root, trial, h)
            if condition is None:
                condition = effective
            require(condition == effective and memory.setdefault(h, size) == size, "configuration changed")
            if trial.isdigit():
                totals.extend(rows)
    print(condition[0], "repeats + scene traces OK")
    write_csv(root / "samples.csv", totals)
    results = []
    for h in HEIGHTS:
        for trial in ["1", "2", "3", "all"]:
            rows = [r for r in totals if r["height"] == h and (trial == "all" or r["trial"] == trial)]
            result = dict(height=h, trial=trial, frames=len(rows), allocation_bytes=memory[h])
            for key in ("mirror", "gpu_ms", "film"):
                result[key+"_p50"], result[key+"_p95"] = stats([r[key] for r in rows])
            result["over60"] = sum(r["gpu_ms"] > 1000/60 for r in rows)
            results.append(result)
            print(*result.values())
    write_csv(root / "summary.csv", results)


def ffmpeg(*args):
    return subprocess.check_output(["ffmpeg", "-nostdin", "-v", "error", "-y", *args])


def wire_contrast(image):
    # In this stationary shot the lowest fine wire crosses the strip along
    # y ~ 213 - .232x. Measure local luma contrast only before the gust.
    def luma(x, y):
        pos = 4 * (y * WIDTH + x)
        b, g, r = image[pos:pos+3]
        return .2126*r + .7152*g + .0722*b

    values = []
    for x in range(32, 480):
        y = round(213 - .232*x)
        background = statistics.mean(luma(x, y+k) for k in (-6, -5, 5, 6))
        values.append(background - min(luma(x, y+k) for k in range(-3, 4)))
    return round(statistics.median(values), 3)


def pictures(root):
    # Compare lossless samples before any scaling or video compression.
    args, strips, metrics = [], {}, []
    for h in HEIGHTS:
        raw = root / f"rlong-{h}/wire.bgra"
        require(raw.stat().st_size == WIDTH*HEIGHT*780*4, "incomplete strip")
        with raw.open("rb") as f, (root / f"rclip-{h}/wire.bgra").open("rb") as first:
            require(first.seek(0, 2) == WIDTH*HEIGHT*480*4, "short recording missing")
            first.seek(0)
            for block in iter(lambda: first.read(1024**2), b""):
                require(f.read(len(block)) == block, "repeated pixels changed")
        args += ["-f", "rawvideo", "-pixel_format", "bgra", "-video_size", f"{WIDTH}x{HEIGHT}",
                 "-framerate", "60", "-i", raw]
        with raw.open("rb") as f:
            for tick in FRAMES:
                f.seek(WIDTH*HEIGHT*tick*4)
                frame = f.read(WIDTH*HEIGHT*4)
                png = raw.parent / f"{tick:04}.png"
                pixels = ffmpeg("-i", png, "-vf", "crop=512:224:2496:480", "-pix_fmt", "bgra",
                                "-f", "rawvideo", "-")
                require(frame == pixels, f"strip mismatch {h} {tick}")
                strips[h, tick] = frame
    write_csv(root / "contrast.csv", [
        dict(height=h, tick=n, fine_wire=wire_contrast(strips[h,n]))
        for h in HEIGHTS for n in (20,144)])
    for tick in FRAMES:
        for a, b in [(1080,1620), (1620,2160), (1080,2160)]:
            x,y = strips[a,tick], strips[b,tick]
            delta = bytes(abs(i-j) for i,j in zip(x,y))
            require(not any(delta[3::4]), "alpha mismatch")
            n = WIDTH * HEIGHT
            metrics.append(dict(tick=tick, left=a, right=b, rgb_mae=round(sum(delta)/(3*n),4),
                                max_delta=max(delta), pct_delta8=round(100*sum(
                                    max(delta[k:k+3]) >= 8 for k in range(0,len(delta),4))/n,3)))
    write_csv(root / "difference.csv", metrics)
    for h in HEIGHTS:
        # Each column in the gallery is a single resolution at three times.
        stills = []
        for tick in (20,260,660):
            stills.extend(["-i", root / f"rlong-{h}/{tick:04}.png"])
        crops = ";".join(f"[{i}:v]crop=512:224:2496:480[w{i}]" for i in range(3))
        ffmpeg(*stills, "-filter_complex", crops+";[w0][w1][w2]vstack=3,scale=1024:1344:flags=neighbor",
               "-frames:v","1",root / f"wires-{h}.png")
    ffmpeg(*args, "-filter_complex", "[0:v][1:v][2:v]vstack=3,scale=1024:1344:flags=neighbor,format=yuv420p",
           "-c:v", "libx264", "-crf", "10", "-preset", "fast", "-movflags", "+faststart", root / "wind.mp4")
    page(root)


def page(root):
    with (root / "summary.csv").open() as f:
        summary = [r for r in csv.DictReader(f) if r["trial"] == "all"]
    with (root / "difference.csv").open() as f:
        metrics = [dict(tick=int(r["tick"]), left=int(r["left"]), right=int(r["right"]),
                        rgb_mae=float(r["rgb_mae"]), pct_delta8=float(r["pct_delta8"]))
                   for r in csv.DictReader(f)]
    template = Path(__file__).with_name("mirror-report.html").read_text()
    (root / "index.html").write_text(template.replace("__SUMMARY__", json.dumps(summary))
                                   .replace("__DIFFERENCE__", json.dumps(metrics)))


def restore(name, dest):
    """Restore the published comparison without a Windows PC or raw video."""
    gallery = runpy.run_path(str(Path(__file__).resolve().parents[1] / "gallery/gallery.py"))
    base = Path("target/windows-link/Mirror-" + name)
    for suffix in ("", "-motion"):
        entry = gallery["read"]("mirror-" + name + suffix)
        for item in entry["files"]:
            rel = Path(item["local"]).relative_to(base)
            output = gallery["safe"](dest, rel)
            if output.exists():
                transfer["check"](output, item)
            else:
                gallery["publish"](gallery["source"](item, "das"), output, item)
    page(dest)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("name")
    p.add_argument("action", choices=["fetch", "timing", "report", "restore"])
    args = p.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+", args.name), "invalid job")
    root = Path("target/windows-link/Mirror-" + args.name)
    if args.action == "restore":
        restore(args.name, root)
        return
    if args.action in ("fetch", "timing"):
        for trial in ["1", "2", "3"] + (["clip", "long"] if args.action == "fetch" else []):
            fetch(root, trial)
    timing(root, args.action != "timing")
    if args.action == "report":
        pictures(root)


if __name__ == "__main__":
    main()
