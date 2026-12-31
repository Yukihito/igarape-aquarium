"""Capture, validate and compare three matched 4K render variants."""
import csv
from itertools import combinations
import json
import math
import re

from observation import TRACES, ffmpeg, require, retrieve, stats, transfer, write_csv

TICKS = (20, 90, 165)
W, H = 512, 288
FRAMES = 180


class Trials:
    def __init__(self, axis, crops):
        self.axis = axis
        self.levels = {"msaa": (2, 4, 8), "internal_k": (4, 6, 8), "lighting": (1, 2, 4)}[axis]
        self.crops = crops

    def fetch(self, root, kind, trial):
        names, get = [], []
        for n in self.levels:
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

    def read_run(self, root, kind, trial, n):
        tag = f"{kind}-{trial}-{n}"
        folder = root / tag
        device = (folder / "device.txt").read_text().strip()
        samples = n if self.axis == "msaa" else 2
        scale = f" SSAA_{n}K" if self.axis == "internal_k" and n != 4 else ""
        if self.axis == "lighting" and n != 1:
            scale = f" FILM_{n}" if kind == "blade" else f" SUN_{n}"
        target = f"3840x2160 / MSAA {samples} / mirror 4"
        require(device.startswith(target + " / NVIDIA GeForce RTX 4070 Ti SUPER / Direct3D 12"), device)
        config = (folder / "render.txt").read_text()
        clip = " CLIP_" + kind.upper() if trial == "clip" else ""
        flags = f"diagnostics=GPU_STAGES MIRROR_1080 MSAA_{samples}{scale}{clip}\n"
        require(flags in config and "target=" + target in config, config)
        with (root / (tag + ".csv")).open() as f:
            raw = list(csv.reader(f))
        mirror, = [r for r in raw if r and r[0] == "mirror"]
        require(mirror[1:5] == ["1920", "1080", "4", "4"], mirror)
        layout, = [r for r in raw if r and r[0] == "scene"]
        require(int(layout[1]) == samples, layout)
        memory = tuple(map(int, layout[2:]))
        if self.axis == "internal_k":
            raster, = [r for r in raw if r and r[0] == "raster"]
            require(list(map(int,raster[1:5])) == [960*n,540*n,3840,2160], raster)
            memory += (int(raster[5]),)
        if self.axis == "lighting":
            layout, = [r for r in raw if r and r[0] == "lighting"]
            width, height, sun_bytes, atlas, tile, film_bytes = map(int,layout[1:])
            sun = 2048 if kind == "blade" else 2048*n
            film = 384*n if kind == "blade" else 384
            require((width,height,atlas,tile) == (sun,sun,3*film,film), layout)
            require(sun_bytes >= sun*sun*4 and film_bytes >= 3*film*film*4, layout)
            memory += (sun_bytes, film_bytes)
            membranes = [float(r[1]) for r in raw if r and r[0] == "membrane"]
            require(len(membranes) == FRAMES, tag)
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
            if self.axis == "lighting":
                # Nested in prepare. Never include it in the sum of top-level stages.
                require(0 <= membranes[i] <= stages["prepare"], (tag,i))
                stages["membrane"] = membranes[i]
            if i >= 24:
                rows.append(dict(scene=kind, trial=trial, **{self.axis: n}, tick=i, gpu_ms=gpu,
                                 road=int(frame["road_reused"]), **stages))
        return rows, memory, re.sub("input=.*\n", "", config.replace(flags,"").replace(target,""))

    def timing(self, root):
        hashes, sizes, runs = {}, {}, []
        def allocation_key(kind, n):
            return (kind == "blade" and self.axis == "lighting", n)
        for kind in self.crops:
            for trial in ("clip", "1", "2", "3"):
                table = json.loads((root / f"files-{kind}-{trial}.json").read_text())
                tape = root / (kind + ("-clip" if trial == "clip" else "") + ".scene")
                for n in self.levels:
                    tag = f"{kind}-{trial}-{n}"
                    def sha(name):
                        return table[tag + "/" + name]["sha256"]
                    require(sha("input.scene") == transfer["digest"](tape), tag)
                    for trace in TRACES:
                        require(hashes.setdefault((kind, trace), sha(trace)) == sha(trace), (tag,trace))
                    require(hashes.setdefault((kind,n), sha("0020.png")) == sha("0020.png"), tag)
                    rows, size, effective = self.read_run(root, kind, trial, n)
                    require(sizes.setdefault(allocation_key(kind,n), size) == size, tag)
                    require(hashes.setdefault("config", effective) == effective, tag)
                    require(hashes.setdefault(kind, [r["road"] for r in rows]) == [r["road"] for r in rows], tag)
                    if trial != "clip":
                        runs.extend(rows)
        if self.axis == "lighting":
            # Both swimmer trials use the very same camera and motion.
            for key in (*TRACES, 1):
                require(hashes["body",key] == hashes["blade",key], key)
        write_csv(root / "samples.csv", runs)
        results = []
        for kind in self.crops:
            for n in self.levels:
                memory = sizes[allocation_key(kind,n)]
                for trial in ["1","2","3","all"]:
                    rows = [r for r in runs if r["scene"] == kind and r[self.axis] == n
                            and (trial == "all" or trial == r["trial"])]
                    result = dict(scene=kind, **{self.axis: n}, trial=trial, frames=len(rows),
                                  color_bytes=memory[0], depth_bytes=memory[1],
                                  reused=sum(r["road"] for r in rows))
                    if self.axis == "internal_k":
                        result["raster_bytes"] = memory[2]
                    keys = ("gpu_ms", "street", "pavement", "detail", "resolve", "mirror", "film")
                    if self.axis == "lighting":
                        result["sun_bytes"], result["membrane_bytes"] = memory[2:]
                        keys += ("shadow","membrane")
                    for key in keys:
                        result[key+"_p50"], result[key+"_p95"] = stats([r[key] for r in rows])
                    result["over60"] = sum(r["gpu_ms"] > 1000/60 for r in rows)
                    results.append(result)
        write_csv(root / "summary.csv", results)
        print(len(runs), "GPU frames, repeat hashes and scene traces OK")

    def images(self, root):
        # Inspect original, lossless pixels. The video is just a viewing aid.
        stills, motion, steps = [], [], []
        for kind, (x, y) in self.crops.items():
            frames, videos, inputs = {}, [], []
            for n in self.levels:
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
                for a, b in combinations(self.levels, 2):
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
                        for n, d in zip(self.levels, diffs):
                            steps.append(dict(scene=kind, tick=t, **{self.axis: n},
                                              rms=round(math.sqrt(sum(v*v for v in d)/len(d))/256,5),
                                              pct16=round(sum(abs(v) >= 16*256 for v in d)*100/len(d),6),
                                              pct32=round(sum(abs(v) >= 32*256 for v in d)*100/len(d),6)))
                        for i,j in ((0,1),(1,2),(0,2)):
                            error = sum(abs(x-y) for x,y in zip(diffs[i],diffs[j]))
                            motion.append(dict(scene=kind, tick=t, left=self.levels[i], right=self.levels[j],
                                               delta_mae=round(error/(len(diffs[i])*256),6)))
                    previous = current
            ffmpeg(*inputs,"-filter_complex","[0:v][1:v][2:v]hstack=3,scale=3072:576:flags=neighbor,format=yuv420p",
                   "-c:v","libx264","-crf","9","-preset","fast","-movflags","+faststart",root/f"{kind}.mp4")
        write_csv(root / "difference.csv", stills)
        write_csv(root / "motion.csv", motion)
        write_csv(root / "steps.csv", steps)
        for n in self.levels:
            args, filters = [], []
            for i,(kind,(x,y)) in enumerate(self.crops.items()):
                t = 20 if kind == "leaf" else 90
                args.extend(["-i",root/f"{kind}-clip-{n}/{t:04}.png"])
                filters.append(f"[{i}:v]crop={W}:{H}:{x}:{y}[s{i}]")
            ffmpeg(*args,"-filter_complex",";".join(filters)+";[s0][s1][s2]vstack=3",
                   "-frames:v","1",root/f"edges-{n}.png")
        columns = [arg for n in self.levels for arg in ("-i",root/f"edges-{n}.png")]
        ffmpeg(*columns,
               "-filter_complex","hstack=3","-frames:v","1",root/"comparison.png")
        playlist = root / "clips.txt"
        playlist.write_text("".join(f"file '{kind}.mp4'\n" for kind in self.crops))
        ffmpeg("-f","concat","-i",playlist,"-c","copy","-movflags","+faststart",root/"edges.mp4")
