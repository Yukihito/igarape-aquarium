"""Offline validation and comparison of the four variants."""
import csv
import json
from pathlib import Path
import re
import runpy
import statistics
import subprocess
import sys

here = Path(__file__).resolve().parent
exp = runpy.run_path(str(here/"cost.py"))
obs, modes, require = (exp[k] for k in ("obs", "modes", "require"))
ffmpeg = obs["ffmpeg"]


def verify(root, timing):
    known = {}
    device = None
    results = []
    prefix = "time" if timing else "video"
    for tag, scene, mode in exp["runs"](timing):
        data = json.loads((root/f"files-{prefix}-{scene}.json").read_text())
        folder = root/tag
        for name in ["device.txt", "render.txt", "frames.csv"] + ([] if timing else ["wire.bgra", "0145.png"]):
            exp["tr"]["check"](folder/name, data[tag+"/"+name])
        current = (folder/"device.txt").read_text()
        if device is None:
            device = current
        require(current == device and "3840x2160 / MSAA 4 / mirror 4" in current, tag)
        cfg = dict(line.split("=", 1) for line in (folder/"render.txt").read_text().splitlines())
        flags = set(cfg["diagnostics"].split())
        require({"QUALITY_HIGH", "WATER_DXR", "SHORE_DXR", "BANK_SURFACE"} <= flags, tag)
        def same(group, value):
            require(known.setdefault(group, value) == value, "mismatch "+str(group)+" "+tag)
        same(("shader", "base" if mode=="write" else mode), cfg.pop("underwater_dxil"))
        same(("config", scene), cfg)
        for f in (*obs["TRACES"], "input.scene"):
            same((scene, f), data[tag+"/"+f]["sha256"])
        tape = Path("target/windows-link", root.name, f"{prefix}-{scene}.scene")
        if tape.exists():
            require(exp["tr"]["digest"](tape) == data[tag+"/input.scene"]["sha256"], tag)
        if timing:
            same(("png", scene, "base" if mode=="write" else mode), data[tag+"/0000.png"]["sha256"])
        frames = list(csv.DictReader((folder/"frames.csv").read_text().splitlines()))
        count = {"bank":216,"hill":210,"litter":240,"edge":216}[scene]
        require(len(frames) == count+24 and all(int(r["warmup"])==int(i<24)
                and int(r["tick"])==i and 0<float(r["gpu_ms"])<float("inf")
                for i,r in enumerate(frames)), tag)
        if timing:
            median, p95 = obs["stats"]([float(f["gpu_ms"]) for f in frames[24:]])
            results.append(dict(tag=tag, scene=scene, mode=mode, n=count, median=median, p95=p95))
    require(len({v for k,v in known.items() if k[0]=="shader"}) == 3, "not three shaders")
    return results


def timing_report(root):
    rows = verify(root, True)
    obs["write_csv"](root/"timings.csv", rows)
    table = []
    for s in exp["scenes"]:
        med = {}
        for m in modes:
            r = [f for f in rows if f["scene"]==s and f["mode"]==m]
            med[m] = [v["median"] for v in r]
            delta = [a-b for a,b in zip(med[m],med["base"],strict=True)]
            table.append(dict(scene=s, mode=m, n=sum(v["n"] for v in r),
                              median=statistics.median(med[m]),
                              p95=statistics.median(v["p95"] for v in r),
                              diff=statistics.median(delta), low=min(delta), high=max(delta)))
    obs["write_csv"](root/"summary.csv", table)
    print((root/"summary.csv").read_text())
    return table


def motion_report(root):
    verify(root, False)
    exe = root.parent/"motion"
    subprocess.run(["rustc","--edition","2021","-O",here/"motion.rs","-o",exe],check=True)
    stats = []
    # Different crops are compared within each scene only.
    for scene in ("bank","edge"):
        paths = [root/f"{scene}-{m}/wire.bgra" for m in ("base","local","general")]
        for a,b,key in [(0,1,"local"),(0,2,"general"),(1,2,"general-local")]:
            rows = subprocess.check_output([exe,paths[a],paths[b]],text=True)
            (root/f"{scene}-{key}.csv").write_text(rows)
            values = list(csv.DictReader(rows.splitlines()))
            stats.append(dict(scene=scene, comparison=key,
                              **{k:sum(int(r[k]) for r in values) for k in ("ge1","ge3","ge8","change8")},
                              **{k:max(int(r[k]) for r in values) for k in ("max","jump")}))
        args = []
        for path in paths:
            args.extend(["-f","rawvideo","-pixel_format","bgra","-video_size","512x288",
                         "-framerate","30","-i",path])
        # Top: base / local / general. Below: pairwise differences x8.
        filters = ("[0]format=gbrp,split=3[a][x][y];[1]format=gbrp,split=3[b][p][q];"
                   "[2]format=gbrp,split=3[c][r][s];[a][b][c]hstack=inputs=3[top];"
                   "[x][p]blend=all_expr='min(255,abs(A-B)*8)'[ab];"
                   "[y][r]blend=all_expr='min(255,abs(A-B)*8)'[ac];"
                   "[q][s]blend=all_expr='min(255,abs(A-B)*8)'[bc];"
                   "[ab][ac][bc]hstack=inputs=3[bot];[top][bot]vstack,format=yuv420p")
        ffmpeg(*args,"-filter_complex",filters,"-c:v","libx264","-crf","10","-preset","fast",
               "-movflags","+faststart",root/(scene+".mp4"))
    obs["write_csv"](root/"motion.csv",stats)
    print((root/"motion.csv").read_text())


def gallery(root, table):
    peaks = {}
    for scene in ("bank", "edge"):
        frames = csv.DictReader((root/f"{scene}-general.csv").read_text().splitlines())
        peaks[scene] = int(max(frames, key=lambda r: int(r["max"]))["tick"])
    page = (here/"cost.html").read_text().replace("/*ROWS*/", json.dumps(table))
    page = page.replace("/*PEAKS*/", json.dumps(peaks))
    (root/"index.html").write_text(page)

if __name__ == "__main__":
    job, = sys.argv[1:]
    require(re.fullmatch("Reuse-[a-zA-Z0-9_-]+", job), "job")
    root = exp["lab"].parent/job
    table = timing_report(root)
    motion_report(root)
    gallery(root, table)
