"""Reproduce the refracted sunlight comparison."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import ffmpeg, require, restore_files, write_csv
from water_study import WaterStudy, TICKS, table, frame

MODES = ("BASE","OFF","FLAT","WIND","7","13")
CROPS = dict(back=("FIN",1536,1232), lift=("FIN",1536,1232), gust=("LEGS",2056,1056))
MOVIE = ("BASE","7","13","WIND")
PAIRS = dict(total=("BASE","13"), old=("OFF","BASE"), wind=("OFF","WIND"),
             touch=("WIND","13"), budget=("7","13"), control=("OFF","FLAT"))


study = WaterStudy("CAUST", MODES, CROPS, MOVIE, PAIRS,
                   dict(prepare="prepare",detail="detail",draw="pavement"), "back")


def controls(root):
    rows = []
    for scene in CROPS:
        for tick in TICKS:
            a,b = (frame(root,scene,m,tick) for m in ("OFF","FLAT"))
            diff = ffmpeg("-i",a,"-i",b,"-filter_complex",
                          "[0]format=gbrp[a];[1]format=gbrp[b];[a][b]blend=all_mode=difference",
                          "-pix_fmt","rgb24","-f","rawvideo","-")
            require(len(diff)==3840*2160*3,(scene,tick))
            rows.append(dict(scene=scene,tick=tick,channels=len(diff)-diff.count(0),
                             maximum=max(diff),absolute_sum=sum(diff)))
    write_csv(root/"control.csv",rows)


def page(root):
    data = dict(grids={s:json.loads((root/(s+"-grid.json")).read_text()) for s in CROPS},
                control=table(root/"control.csv"),summary=table(root/"summary.csv"),
                motion={s:table(root/(s+"-motion.csv")) for s in CROPS},
                areas=sum((table(root/(s+"-areas.csv")) for s in CROPS),[]))
    html = Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(html.replace("__DATA__",json.dumps(data,allow_nan=False)))



def publish(root,name):
    hero = [frame(root,"back",mode,90) for mode in ("BASE","13")]
    files = [root/"revision.txt",*(root/(s+".mp4") for s in CROPS)]
    for pattern in ("*.json","*.scene","*-*/render.txt","*-*/*.png","*-*/*.csv","*-*/device.txt","*.csv"):
        files.extend(sorted(root.glob(pattern)))
    subprocess.run(["tools/gallery.sh","add","caustics-"+name,*hero,
                    "--title","14　波が集める朝の光","--labels","現行","屈折した光束",
                    "--note","水面を叩いた波、泳ぎ出すアノマロカリス、三葉虫と風。水の深さで動く光の位置を見比べる。",
                    "--settings","4K  ／  7×7・13×13  ／  60 Hz",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/caustics-report.py {name} restore",
                    "--attach",*(f for f in files if f not in hero)],check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args = parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root = Path("target/windows-link/Caustics-"+args.name)
    if args.action=="restore":
        restore_files(root,root,["caustics-"+args.name])
        study.verify(root)
        return page(root)
    if args.action=="publish":
        return publish(root,args.name)
    if args.action=="fetch":
        for scene in CROPS:
            study.fetch(root,scene)
    study.verify(root)
    if args.action=="report":
        for scene in CROPS:
            study.areas(root,scene)
            study.movie(root,scene)
            study.maps(root,scene)
        controls(root)
        page(root)


if __name__=="__main__":
    main()
