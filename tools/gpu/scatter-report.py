"""Reproduce the underwater scattering comparison."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import ffmpeg, require, restore_files, write_csv
from water_study import WaterStudy, TICKS, table, frame

MODES = ("BASE","LOSS","OPEN","SUN","4","16")
CROPS = dict(escape=("PLUME",768,1248), deep=("FIN",1536,1232), clear=("LEGS",2056,1056))
MOVIE = ("BASE","4","16","SUN")
PAIRS = dict(total=("BASE","16"), dust=("SUN","16"), shadow=("OPEN","SUN"),
             source=("LOSS","OPEN"), budget=("4","16"), extinction=("BASE","LOSS"))

study = WaterStudy("FOG", MODES, CROPS, MOVIE, PAIRS,
                   dict(film="film",detail="detail",draw="pavement"), "escape")


def contrast(root):
    # Matched crops, identical camera motion. Measure detail at a fixed
    # distance in display pixels without passing through the video encoder.
    rows = []
    for scene,(_,x,y) in CROPS.items():
        for tick in TICKS:
            for mode in MODES:
                clip = ffmpeg("-i",frame(root,scene,mode,tick),"-vf",f"crop=512:288:{x}:{y}",
                              "-pix_fmt","gray","-f","rawvideo","-")
                require(len(clip)==512*288,scene)
                top = b"".join(clip[i:i+504] for i in range(0,512*280,512))
                def difference(offset):
                    other = b"".join(clip[i+offset:i+offset+504] for i in range(0,512*280,512))
                    return sum(abs(a-b) for a,b in zip(top,other,strict=True))/len(top)
                rows.append(dict(scene=scene,tick=tick,mode=mode,mean=round(sum(clip)/len(clip),5),
                                 detail=round(.5*(difference(8)+difference(8*512)),6)))
    write_csv(root/"contrast.csv",rows)


def page(root):
    data = dict(grids={s:json.loads((root/(s+"-grid.json")).read_text()) for s in CROPS},
                series=table(root/"series.csv"),contrast=table(root/"contrast.csv"),
                summary=table(root/"summary.csv"),
                motion={s:table(root/(s+"-motion.csv")) for s in CROPS},
                areas=sum((table(root/(s+"-areas.csv")) for s in CROPS),[]))
    html = Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(html.replace("__DATA__",json.dumps(data,allow_nan=False)))



def publish(root,name):
    hero = [frame(root,"escape",mode,90) for mode in ("BASE","16")]
    files = [root/"revision.txt",*(root/(s+".mp4") for s in CROPS)]
    for pattern in ("*.json","*.scene","*-*/render.txt","*-*/*.png","*-*/*.csv","*-*/device.txt","*.csv"):
        files.extend(sorted(root.glob(pattern)))
    subprocess.run(["tools/gallery.sh","add","scatter-"+name,*hero,
                    "--title","15　水の中で見える光","--labels","現行","水中の体積散乱",
                    "--note","逃げた後に残る砂煙、ヒレ越しの水の陰り、三葉虫のいる浅瀬。光の減衰と散乱を分けて観察する。",
                    "--settings","4K  ／  4・16分割  ／  60 Hz",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/scatter-report.py {name} restore",
                    "--attach",*(f for f in files if f not in hero)],check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args = parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root = Path("target/windows-link/Scatter-"+args.name)
    if args.action=="restore":
        restore_files(root,root,["scatter-"+args.name])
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
        contrast(root)
        page(root)


if __name__=="__main__":
    main()
