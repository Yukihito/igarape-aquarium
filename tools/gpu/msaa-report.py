"""Compare only primary scene MSAA, with a fixed 1080p 4x reflection."""
import argparse
import csv
import json
from pathlib import Path
import re
import sys
import subprocess

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import require, restore_files, retrieve
from trials import FRAMES, Trials

CROPS = {"leaf": (768, 496), "feeler": (2192, 1216), "fin": (1536, 1232)}
trial_set = Trials("msaa", CROPS)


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
                trial_set.fetch(root, kind, trial)
    trial_set.timing(root)
    if args.action == "report":
        trial_set.images(root)
        page(root)


if __name__ == "__main__":
    main()
