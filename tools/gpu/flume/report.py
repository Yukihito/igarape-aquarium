"""DFG cylinder wake and analytic shear decay. Standard library only."""
import argparse
import csv
import json
import math
from pathlib import Path
import re
import statistics as stats
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from observation import require, restore_files, retrieve, transfer, write_csv

RUNS = dict(steady=(40,25,20), coarse=(20,25,100), middle=(40,25,100),
            half=(40,50,100), fine=(60,25,100), matched=(20,50,100), refined=(60,50,100))
RUNS.update({f"shear-{d}-{r}":(d,r,0) for d,r,_ in list(RUNS.values())[1:]})
FIELDS = ("steady","middle","refined")
FILES = [s+".csv" for s in RUNS]+[s+".uv" for s in FIELDS]+["revision.txt"]


def fetch(root):
    retrieve(root, "experiments/"+root.name+"/", "channel", FILES, FILES)


def frequency(rows):
    # Crossing the same phase with the same sign excludes the drag harmonic.
    zeros = [a["t"]-a["cl"]*(b["t"]-a["t"])/(b["cl"]-a["cl"])
             for a,b in zip(rows,rows[1:]) if a["cl"]<=0<b["cl"]]
    require(len(zeros)>=6, "too few lift cycles")
    return (len(zeros)-1)/(zeros[-1]-zeros[0])


def analyse(root):
    manifest = json.loads((root/"files-channel.json").read_text())
    for name in FILES:
        transfer["check"](root/name, manifest[name])
    for name in FIELDS:
        require((root/(name+".uv")).stat().st_size==161*440*82*4,name)
    result,series=[],{}
    for name,(d,rate,reynolds) in RUNS.items():
        with (root/(name+".csv")).open() as fh:
            rows=[{k:float(v) for k,v in row.items()} for row in csv.DictReader(fh)]
        require(len(rows)==(1401 if reynolds else 101), name)
        for i,r in enumerate(rows):
            require(all(math.isfinite(v) for v in r.values()) and
                    (r["d"],r["rate"],r["re"],r["tick"],r["t"])==
                    (d,rate,reynolds,i*d*rate//10,i/10) and r["gpu_ms"]>0,(name,i))
        gpu=sum(r["gpu_ms"] for r in rows[1:])
        cells=22*d*41*d//10 if reynolds else 32*d
        record=dict(name=name,d=d,dt=1/(d*rate),re=reynolds,gpu_ms=round(gpu,3),
                    mlups=round(cells*rows[-1]["tick"]/gpu/1000,2),
                    st="",cd="",cl="",flux_gap="",rel_l2="")
        if reynolds:
            tail=rows[1000:]
            steady=reynolds==20
            reduce=stats.mean if steady else max
            record.update(st="" if steady else round(frequency(tail),6),
                          cd=round(reduce(r["cd"] for r in tail),6),
                          cl=round(reduce(r["cl"] for r in tail),6),
                          flux_gap=round(stats.mean(r["flux_out"]-r["flux_in"] for r in tail),7))
            series[name]=[[r["cd"],r["cl"]] for r in rows]
        else:
            record["rel_l2"]=rows[-1]["rel_l2"]
        if reynolds==100:
            # Coarse regressions, distinct from the tighter published intervals.
            require(.28 < record["st"] < .32 and 3 < record["cd"] < 3.5
                    and .8 < record["cl"] < 1.2, name)
        if reynolds==20:
            require(max(abs(r["cl"]) for r in tail)<.02 and 5.3<record["cd"]<5.9,name)
        if reynolds:
            require(abs(record["flux_gap"])<.012,name)
        else:
            require(record["rel_l2"]<.006,name)
        result.append(record)
    write_csv(root/"summary.csv",result)
    return result,series


def movies(root):
    exe=root/"wake"
    subprocess.run(["rustc","-O",HERE/"wake.rs","-o",exe],check=True)
    for s in FIELDS:
        with subprocess.Popen([exe,root/(s+".uv")],stdout=subprocess.PIPE) as frames:
            subprocess.run(["ffmpeg","-nostdin","-v","error","-y","-f","rawvideo",
                            "-pix_fmt","rgb24","-s","1280x448","-r","30","-i","-",
                            "-c:v","libx264","-threads","4","-crf","13","-preset","fast",
                            "-pix_fmt","yuv420p","-movflags","+faststart",root/(s+".mp4")],
                           stdin=frames.stdout,check=True)
            require(frames.wait()==0,s)
        subprocess.run(["ffmpeg","-nostdin","-v","error","-y","-ss","6.2","-i",root/(s+".mp4"),
                        "-frames:v","1",root/(s+".png")],check=True)


def probes(root,s):
    # The flow probe uses the recorded velocities at 10 samples per diameter.
    # Encode a compact copy directly in the page for file:// playback.
    import array
    import base64
    xy=array.array('h',(root/(s+".uv")).read_bytes())
    if sys.byteorder!="little":
        xy.byteswap()
    return base64.b64encode(bytes(128+round((xy[i]+xy[i+2]+xy[i+880]+xy[i+882])/768)
                     for y in range(0,82*161,2) for x in range(0,240,2)
                     for i in (880*y+2*x,880*y+2*x+1))).decode("ascii")


def page(root):
    rows,series=analyse(root)
    data=dict(rows=rows,series=series,flow={s:probes(root,s) for s in FIELDS})
    template=(HERE/"flume.html").read_text()
    (root/"index.html").write_text(template.replace("__DATA__",json.dumps(data,allow_nan=False)))


def publish(root,name):
    paths=[root/(s+".png") for s in ("steady","refined")]
    attachments=[root/n for n in FILES+["files-channel.json","middle.png","summary.csv"]]
    subprocess.run(["tools/gallery.sh","add","flume-"+name,*paths,
                    "--title","17　仮想水槽と円柱の後流","--labels","静かな後流","交互に離れる渦",
                    "--note","同じ円柱を流れが回り込む。渦と揚力の同期、格子と時間刻みによる誤差を観察する。",
                    "--settings","D2Q9  ／  Re 20・100  ／  直径20〜60セル",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/flume/report.py {name} restore",
                    "--attach",*attachments,*(root/(s+".mp4") for s in FIELDS)],check=True)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args=parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root=Path("target/windows-link/Flume-"+args.name)
    if args.action=="fetch":
        fetch(root)
        analyse(root)
    elif args.action=="report":
        analyse(root)
        movies(root)
        page(root)
    elif args.action=="restore":
        restore_files(root,root,["flume-"+args.name])
        page(root)
    else:
        publish(root,args.name)
