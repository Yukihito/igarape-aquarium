"""Reproduce the tissue transmission comparison."""
import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import ffmpeg, require, restore_files, write_csv
from water_study import WaterStudy, TICKS, table, frame

MODES = ("BASE","FIN","SKIN","POINT","4","12")
CROPS = dict(rim=("FIN",1536,1232), front=("FIN",1536,1232),
             leaf=("LITTER",1304,586), lift=("FIN",1536,1232))
MOVIE = ("BASE","4","12","POINT")
PAIRS = dict(total=("BASE","12"), fin=("BASE","FIN"), skin=("BASE","SKIN"),
             spread=("POINT","12"), budget=("4","12"), local=("BASE","POINT"))

study = WaterStudy("TISSUE", MODES, CROPS, MOVIE, PAIRS,
                   dict(detail="detail"), "rim", dict(rim="--backlight",front=""))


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
    # The lighting switch compares the same animal at the same pose.
    for part in range(2):
        def mount(scene):
            records = json.loads((root/f"files-{scene}{part}.json").read_text())
            return {path.removeprefix(scene): item["sha256"]
                    for path,item in records.items()
                    if path.endswith(("/pose.csv","/animals.csv","/input.scene","/selection.csv"))}
        a, b = mount("rim"), mount("front")
        require(len(a)==12 and a==b, "different specimen motion")
    data = dict(grids={s:json.loads((root/(s+"-grid.json")).read_text()) for s in CROPS},
                series=table(root/"series.csv"),contrast=table(root/"contrast.csv"),
                summary=table(root/"summary.csv"),
                motion={s:table(root/(s+"-motion.csv")) for s in CROPS},
                areas=sum((table(root/(s+"-areas.csv")) for s in CROPS),[]))
    require(len(data["series"])==3600 and len(data["areas"])==72 and
            len(data["contrast"])==72 and all(len(rows)==180 for rows in data["motion"].values()),
            "incomplete observation")
    html = Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(html.replace("__DATA__",json.dumps(data,allow_nan=False)))



def publish(root,name):
    hero = [frame(root,"rim",mode,90) for mode in ("BASE","12")]
    files = [root/"revision.txt",*(root/(s+".mp4") for s in CROPS)]
    for pattern in ("*.json","*.scene","*-*/render.txt","*-*/*.png","*-*/*.csv","*-*/device.txt","*.csv"):
        files.extend(sorted(root.glob(pattern)))
    subprocess.run(["tools/gallery.sh","add","tissue-"+name,*hero,
                    "--title","16　ヒレと外皮を通る光","--labels","現行","組織内の光の広がり",
                    "--note","標本室の逆光と通常照明、浅瀬の落ち葉と砂底。薄い遊泳ヒレと厚い外皮を分けて比較する。",
                    "--settings","4K  ／  1・4・12地点  ／  60 Hz",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/tissue-report.py {name} restore",
                    "--attach",*(f for f in files if f not in hero)],check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args = parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root = Path("target/windows-link/Tissue-"+args.name)
    if args.action=="restore":
        restore_files(root,root,["tissue-"+args.name])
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
