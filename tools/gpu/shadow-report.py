"""Measure independent changes to the sun depth and fin extinction maps."""
import argparse
import csv
import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import ffmpeg, require, restore_files, transfer, retrieve, write_csv
from trials import FRAMES, H, TICKS, Trials, W

CROPS = {"canopy": (1392, 216), "body": (1064, 1816), "blade": (1576, 1560)}
SPOTS = {
    "canopy": [(1848,326,256)]*3,
    "body": [(1550,2015,352),(1152,2008,352),(1128,1440,352)],
    "blade": [(1488,2010,288),(1360,1840,288),(2160,1530,288)],
}
TRIALS = Trials("lighting", CROPS)


def heights(root):
    # Use the exact road mesh interpolation shared with the Windows build.
    path = root / "body-clip-1/animals.csv"
    expected = json.loads((root/"files-body-clip.json").read_text())["body-clip-1/animals.csv"]
    transfer["check"](path, expected)
    exe = root / "shadow-height"
    subprocess.run(["cargo", "build", "--release", "--offline", "--locked", "--lib",
                    "--no-default-features", "--features", "asase"], check=True)
    subprocess.run(["rustc", "-C", "lto=thin", "-O", "--edition", "2024",
                    Path(__file__).with_name("shadow-height.rs"),
                    "--extern", "igarape=target/release/libigarape.rlib", "-L", "target/release/deps",
                    "-o", exe], check=True)
    with path.open("rb") as src, (root/"height.csv").open("wb") as dst:
        subprocess.run([exe], stdin=src, stdout=dst, check=True)


def footprints(root):
    # The movie stays on a fixed area, so also measure the whole frame and
    # the area followed by the first button for each subject.
    records = []
    for scene, views in SPOTS.items():
        for t,(cx,cy,w) in zip(TICKS,views,strict=True):
            h = w*9//16
            x, y = cx-w//2, min(cy-h//2,2160-h)
            for n in (2,4):
                diff = ffmpeg("-i",root/f"{scene}-clip-1/{t:04}.png",
                              "-i",root/f"{scene}-clip-{n}/{t:04}.png",
                              "-filter_complex","[0:v]format=gbrp[a];[1:v]format=gbrp[b];"
                              "[a][b]blend=all_mode=difference", "-pix_fmt","rgb24","-f","rawvideo","-")
                require(len(diff) == 3840*2160*3, scene)
                patch = b"".join(diff[i:i+3*w] for i in range(3*(3840*y+x),3*(3840*(y+h)+x),3840*3))
                require(len(patch) == w*h*3, scene)
                records.append(dict(scene=scene,tick=t,lighting=n,x=x,y=y,width=w,height=h,
                                    frame_mae=round(sum(diff)/len(diff),6),frame_max=max(diff),
                                    spot_mae=round(sum(patch)/len(patch),6),spot_max=max(patch)))
    write_csv(root/"footprints.csv",records)


def compare(root):
    for t in TICKS:
        require(transfer["digest"](root/f"blade-clip-1/{t:04}.png") ==
                transfer["digest"](root/f"body-clip-1/{t:04}.png"), t)
    for scene in CROPS:
        # Subtract before scaling and before any conversion to YUV or H.264.
        inputs = []
        for n in (1,4):
            inputs.extend(["-f","rawvideo","-pixel_format","bgra","-video_size",f"{W}x{H}",
                           "-framerate","60","-i",root/f"{scene}-clip-{n}/wire.bgra"])
        ffmpeg(*inputs, "-filter_complex",
               "[0:v]format=gbrp,split[a][a0];[1:v]format=gbrp,split[b][b0];"
               "[a0][b0]blend=all_mode=difference,lutrgb=r=val*8:g=val*8:b=val*8[d];"
               "[a][b][d]hstack=3,scale=3072:576:flags=neighbor,format=yuv420p",
               "-c:v","libx264","-crf","9","-preset","fast","-movflags","+faststart",
               root/f"{scene}-delta.mp4")


def page(root):
    def table(file):
        with (root/file).open() as f:
            return list(csv.DictReader(f))

    rows = []
    altitude = table("height.csv")
    require([int(r["tick"]) for r in altitude] == list(range(FRAMES)), "missing height")
    for r in table("summary.csv"):
        if r["trial"] != "all":
            continue
        scene, n = r["scene"], int(r["lighting"])
        require(scene in CROPS and n in TRIALS.levels, r)
        row = {k:float(r[k]) for k in ("gpu_ms_p50","gpu_ms_p95","shadow_p50","membrane_p50","film_p50")}
        row.update(scene=scene,n=n,sun=int(r["sun_bytes"])/1048576,
                   film=int(r["membrane_bytes"])/1048576,over60=int(r["over60"]))
        rows.append(row)
    require(len(rows) == 9, "missing timings")
    template = Path(__file__).with_suffix(".html").read_text()
    data = dict(rows=rows, altitude=[float(v["above_bed_mm"]) for v in altitude],
                differences=table("difference.csv"), spots=SPOTS, footprints=table("footprints.csv"))
    (root / "index.html").write_text(template.replace("__DATA__", json.dumps(data, allow_nan=False)))


def restore(name, dest):
    restore_files(Path("target/windows-link/SHADOW-"+name),dest,
                  ["shadow-"+name,"shadow-"+name+"-motion"])
    page(dest)


def publish(name, root):
    command = ["tools/gallery.sh","add"]
    meta = ["--settings","4K 出力 ／ 主画面 2× MSAA ／ 反射 1080p 4×",
            "--report",root/"index.html","--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
            "--command","python3 -I -S -B tools/gpu/shadow-report.py "+name+" restore"]
    files = [root/"edges-2.png", root/"comparison.png", root/"revision.txt"]
    for pattern in ("*-poster.png","*.scene","files-*.json","*-clip-?/*.png","*-clip-?/render.txt",
                    "body-clip-1/animals.csv"):
        files.extend(sorted(root.glob(pattern)))
    files.extend(root/f for f in ("summary.csv","samples.csv","difference.csv","motion.csv","steps.csv","height.csv","footprints.csv"))
    key = "shadow-" + name
    subprocess.run(command+[key,root/"edges-1.png",root/"edges-4.png",
                   "--labels","現行","影の一辺を4倍","--title","04　光の通り道",
                   "--note","上から白線の木漏れ日、付属肢の影、ヒレ越しの砂底。太陽とヒレの精度を別々に変えました。",
                   *meta,"--attach",*files],check=True)
    subprocess.run(command+[key+"-motion",root/"edges.mp4","--title","04　砂底から離れる影",
                   "--labels","左から 現行・一辺2倍・4倍","--note","木漏れ日、付属肢、ヒレの順に各3秒。出力はすべて4Kからの切り出し。",
                   *meta,"--attach",*(root/f"{k}{suffix}.mp4" for k in CROPS for suffix in ("","-delta"))],check=True)


def main():
    p = argparse.ArgumentParser()
    p.add_argument("name")
    p.add_argument("action",choices=["fetch","report","restore","publish"])
    args = p.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid job")
    root = Path("target/windows-link/SHADOW-"+args.name)
    if args.action == "restore":
        return restore(args.name,root)
    if args.action == "publish":
        return publish(args.name,root)
    if args.action == "fetch":
        for trial in ("clip","1","2","3"):
            for kind in CROPS:
                TRIALS.fetch(root,kind,trial)
        names = ["body-clip-1/animals.csv"]
        retrieve(root, "experiments/"+root.name+"/", "height", names, names)
    TRIALS.timing(root)
    if args.action == "report":
        TRIALS.images(root)
        heights(root)
        compare(root)
        footprints(root)
        page(root)


if __name__ == "__main__":
    main()
