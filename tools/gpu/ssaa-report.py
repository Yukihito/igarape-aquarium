"""Compare matched internal resolutions and optional prior MSAA frames."""
import argparse
import csv
import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import ffmpeg, require, restore_files, transfer, write_csv
from trials import FRAMES, H, TICKS, Trials, W

CROPS = {"leaf": (768, 496), "glint": (1192, 992), "fin": (1536, 1232)}
TRIALS = Trials("internal_k", CROPS)
WAVES = (52, 60, 70)


def hotspot(root):
    """The ripple crosses the solar disc between two full 4K marks."""
    rows = []
    for n in TRIALS.levels:
        with (root / f"glint-clip-{n}/wire.bgra").open("rb") as f:
            for tick in range(FRAMES):
                data = f.read(W*H*4)
                require(len(data) == W*H*4, tick)
                # A small fixed region makes full-frame lossless transfers unnecessary.
                if tick in WAVES:
                    subprocess.run(["ffmpeg","-nostdin","-v","error","-y",
                        "-f","rawvideo","-video_size",f"{W}x{H}","-pixel_format","bgra",
                        "-i","-","-frames:v","1",root/f"wave-{n}-{tick}.png"], input=data, check=True)
                # Count pixels that are bright in every channel, not just blue sky.
                bright = sum(min(r,g,b) >= 240 for r,g,b in zip(data[2::4],data[1::4],data[0::4]))
                rows.append(dict(internal_k=n,tick=tick,bright_pixels=bright))
    write_csv(root / "glint.csv", rows)


def reference(root, previous):
    """Only enable the extra column when both native 4K renders match."""
    for k in ("leaf","fin"):
        for tick in TICKS:
            name = f"{tick:04}.png"
            a = previous / f"{k}-clip-2" / name
            b = root / f"{k}-clip-4" / name
            require(transfer["digest"](a) == transfer["digest"](b), "4K baseline differs: " + str(a))
            src = previous / f"{k}-clip-8" / name
            target = root / f"msaa-{k}-{tick}.png"
            if target.exists():
                require(transfer["digest"](src) == transfer["digest"](target), target)
            else:
                target.hardlink_to(src)


def spots(root):
    """Match the first view of each subject, at lossless output resolution."""
    rows = []
    for key, tick, cx, cy, width, label in [
        ("leaf",20,870,628,192,"leaf_tip"), ("leaf",20,1000,590,160,"veins"),
        ("glint",60,256,144,384,"wave"), ("fin",90,1706,1440,224,"rays"),
        ("fin",90,598,510,256,"sand"), ("fin",90,1900,1050,288,"body")]:
        height = width*9//16
        clips = {}
        for n in TRIALS.levels:
            img = root/f"{key}-clip-{n}/{tick:04}.png"
            clips[str(n)+"K"] = img if key != "glint" else root/f"wave-{n}-{tick}.png"
        prior = root/f"msaa-{key}-{tick}.png"
        if prior.exists():
            clips["MSAA8"] = prior
        for condition, img in clips.items():
            data = ffmpeg("-i",img,"-vf",f"crop={width}:{height}:{cx-width//2}:{cy-height//2}",
                          "-pix_fmt","rgb24","-f","rawvideo","-")
            require(len(data) == width*height*3, img)
            if condition == "4K":
                baseline = data
                continue
            delta = bytes(abs(x-y) for x,y in zip(data,baseline))
            pct = sum(max(delta[i:i+3])>=8 for i in range(0,len(delta),3))*100/(width*height)
            rows.append(dict(spot=label,tick=tick,variant=condition,rgb_mae=round(sum(delta)/len(delta),5),
                             pct_delta8=round(pct,4)))
    write_csv(root/"spots.csv",rows)


def page(root):
    def table(file):
        with (root/file).open() as f:
            return list(csv.DictReader(f))

    rows = []
    steps = table("steps.csv")
    for r in table("summary.csv"):
        if r["trial"] != "all":
            continue
        scene, n = r["scene"], int(r["internal_k"])
        require(scene in CROPS and n in TRIALS.levels, r)
        changes = [float(v["pct32"]) for v in steps
                   if v["scene"] == scene and int(v["internal_k"]) == n]
        require(len(changes) == FRAMES-1, scene)
        row = {key:float(r[key]) for key in ("gpu_ms_p50","gpu_ms_p95","film_p50","pavement_p50","resolve_p50")}
        row.update(scene=scene,k=n,mib=int(r["raster_bytes"])/1048576,
                   change=sum(changes)/len(changes),over60=int(r["over60"]))
        rows.append(row)
    require(len(rows) == 9, "missing timings")
    prior = all((root/f"msaa-{k}-{t}.png").is_file() for k in ("leaf","fin") for t in TICKS)
    template = Path(__file__).with_suffix(".html").read_text()
    data = dict(rows=rows, prior=prior, crops=CROPS, waves=WAVES)
    (root / "index.html").write_text(template.replace("__DATA__", json.dumps(data, allow_nan=False)))


def restore(name, dest):
    restore_files(Path("target/windows-link/SSAA-"+name),dest,
                  ["ssaa-"+name,"ssaa-"+name+"-motion"])
    page(dest)


def publish(name, root):
    command = ["tools/gallery.sh","add"]
    meta = ["--settings","4K 出力 ／ 主画面 2× MSAA ／ 反射 1080p 4×",
            "--report",root/"index.html","--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
            "--command","python3 -I -S -B tools/gpu/ssaa-report.py "+name+" restore"]
    files = [root/"edges-6.png", root/"comparison.png", root/"revision.txt"]
    for pattern in ("*-poster.png","*.scene","files-*.json","*-clip-?/*.png","*-clip-?/render.txt",
                    "msaa-*.png","wave-*.png"):
        files.extend(sorted(root.glob(pattern)))
    files.extend(root/f for f in ("summary.csv","samples.csv","difference.csv","motion.csv","steps.csv","glint.csv","spots.csv"))
    key = "ssaa-" + name
    subprocess.run(command+[key,root/"edges-4.png",root/"edges-8.png",
                   "--labels","4K　現行","8K → 4K","--title","03　光の粒と砂の粒",
                   "--note","葉と水面とヒレの細部を、描画する画素数を変えて比べます。",
                   *meta,"--attach",*files],check=True)
    subprocess.run(command+[key+"-motion",root/"edges.mp4","--title","03　波紋が光をほどく瞬間",
                   "--labels","左から 4K・6K・8K","--note","木の葉、水面、アノマロカリスの順に各3秒。出力はすべて4Kからの切り出し。",
                   *meta,"--attach",*(root/f"{k}.mp4" for k in CROPS)],check=True)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("name")
    p.add_argument("action",choices=["fetch","report","restore","publish"])
    p.add_argument("--msaa",type=Path,help="optional verified MSAA observation for direct comparison")
    args = p.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid job")
    root = Path("target/windows-link/SSAA-"+args.name)
    if args.action == "restore":
        return restore(args.name,root)
    if args.action == "publish":
        return publish(args.name,root)
    if args.action == "fetch":
        for trial in ("clip","1","2","3"):
            for kind in CROPS:
                TRIALS.fetch(root,kind,trial)
    TRIALS.timing(root)
    if args.action == "report":
        TRIALS.images(root)
        hotspot(root)
        if args.msaa:
            reference(root,args.msaa)
        spots(root)
        page(root)


if __name__ == "__main__":
    main()
