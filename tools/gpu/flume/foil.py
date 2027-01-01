"""Check and present a matched set of single-foil oscillations."""
import argparse
import array
import base64
import csv
import json
import math
from pathlib import Path
import re
import statistics
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from observation import require, restore_files, retrieve, transfer, write_csv


def load_plan():
    plan = {}
    for line in (HERE/"strokes.txt").read_text().splitlines():
        key, *values = line.split()
        require(re.fullmatch("[a-z_]+", key) and key not in plan and len(values)==6,key)
        plan[key] = tuple(map(float, values))
    return plan


PLAN = load_plan()
CASES = ("still","small","base","large","slow","fast","slice","steep","broad")
HIGH = {s:("refined" if s=="base" else s+"_check") for s in CASES}
FILES = ["revision.txt"]+[k+".csv" for k in PLAN]+[k+".uv" for k,row in PLAN.items() if row[-1]==1]


def fetch_inputs(root):
    retrieve(root,"experiments/"+root.name+"/","foil",FILES,FILES)


def movie(root):
    exe=root/"foilmovie"
    subprocess.run(["rustc","-O","--cfg","foil",HERE/"wake.rs","-o",exe],check=True)
    for s,name in HIGH.items():
        print("movie",s,flush=True)
        with subprocess.Popen([exe,root/(name+".uv"),root/(name+".csv")],stdout=subprocess.PIPE) as frames:
            subprocess.run(["ffmpeg","-nostdin","-v","error","-y","-f","rawvideo","-pix_fmt","rgb24",
                            "-s","1280x512","-r","30","-i","-","-c:v","libx264","-threads","4",
                            "-crf","15","-preset","fast","-pix_fmt","yuv420p","-movflags","+faststart",
                            root/(s+".mp4")],stdin=frames.stdout,check=True)
            require(frames.wait()==0,s)
        subprocess.run(["ffmpeg","-nostdin","-v","error","-y","-ss","4.4","-i",root/(s+".mp4"),
                        "-frames:v","1",root/(s+".png")],check=True)

def read_log(path, config):
    d,rate,a,f,alpha,mode=config
    with path.open() as fh:
        log=[{k:float(v) for k,v in row.items()} for row in csv.DictReader(fh)]
    require(len(log)==641,path)
    for i,r in enumerate(log):
        require(all(math.isfinite(x) for x in r.values()) and r["gpu_ms"]>0 and
                r["peak"]<8 and r["tick"]==round(i*d*rate/(40*f)) and r["cycle"]==i/40
                and tuple(r[k] for k in ("d","rate","a","f","alpha","enabled"))==
                (d,rate,a,f,alpha,int(mode!=2)),(path,i))
        if i>=120:
            phi=math.tau*i/40
            angle=r["theta"]+math.atan(math.tau*f*a*math.cos(phi))
            require(abs(r["h"]-a*math.sin(phi))<1e-6 and
                    abs(angle-math.radians(alpha)*math.cos(phi))<1e-6,(path,i))
    return log


def mean(log,key):
    return statistics.mean(r[key] for r in log)


def cycles(log):
    # The observation ending at tick i integrates (i-1,i]. Exclude the
    # initialisation sample, so no phase gets double weight.
    return [mean(log[i:i+40],"ct") for i in range(1,641,40)]


def velocity(root,key):
    v=array.array("h",(root/(key+".uv")).read_bytes())
    if sys.byteorder!="little":
        v.byteswap()
    require(len(v)==81*80*200*2,key)
    return v


def section(v):
    # Mean profile three chords behind the pivot, averaging two adjacent
    # columns and two full periods (the repeated endpoint is omitted).
    return [sum(v[400*(80*t+y)+2*x] for t in range(80) for x in (99,100))/(4096*160)
            for y in range(80)]


def analyse(root):
    inventory=json.loads((root/"files-foil.json").read_text())
    require(set(inventory)==set(FILES),"incomplete run")
    for name in FILES:
        transfer["check"](root/name,inventory[name])
    logs={key:read_log(root/(key+".csv"),plan) for key,plan in PLAN.items()}
    require(all(r["ct"]==r["cy"]==r["cp"]==0 and abs(r["peak"]-1)<.0001
                for r in logs["empty"]),"empty channel")
    for a,b in zip(logs["base"],logs["reverse"],strict=True):
        require(abs(a["ct"]-b["ct"])<.001 and abs(a["cy"]+b["cy"])<.001,"reflection")
    rows=[]
    for key,log in logs.items():
        tail=log[-160:]
        per=cycles(log)
        ct,cp=mean(tail,"ct"),mean(tail,"cp")
        require(abs(ct-mean(tail,"raw_ct"))<1e-6 and
                abs(cp-mean(tail,"raw_cp"))<1e-6,"interior inertia")
        profile=section(velocity(root,key)) if PLAN[key][-1]==1 else None
        rows.append(dict(name=key,d=log[0]["d"],rate=log[0]["rate"],
                         ct=round(ct,6),cy=round(mean(tail,"cy"),6),cp=round(cp,6),
                         spread=round(max(per[-4:])-min(per[-4:]),6),
                         core=round(statistics.mean(profile[36:44]),6) if profile else "",
                         flux_gap=round(mean(tail,"flux_gap"),7),
                         gpu_ms=round(sum(r["gpu_ms"] for r in log[1:]),3)))
    for k in ("still","still_check"):
        require(mean(logs[k][-160:],"ct")<0 and mean(logs[k][-160:],"cp")==0,k)
    write_csv(root/"summary.csv",rows)
    return {r["name"]:r for r in rows},logs


def probe(v):
    # 2x2 local averages. Quantize to signed 8-bit per channel, scale U/24.
    return base64.b64encode(bytes(128+round((v[i]+v[i+2]+v[i+400]+v[i+402])*24/16384)
        for y in range(0,80*81,2) for x in range(0,200,2)
        for i in (400*y+2*x,400*y+2*x+1))).decode("ascii")


def page(root):
    rows,logs=analyse(root)
    cases={}
    for k,h in HIGH.items():
        v=velocity(root,h)
        cases[k]=dict(low=rows[k],high=rows[h],profile=section(v),flow=probe(v),
                      cycles=cycles(logs[h]),motion=logs[h][-81:])
    data=dict(cases=cases,checks=[rows[k] for k in ("base","fine","half","refined")])
    html=(HERE/"foil.html").read_text().replace("__DATA__",json.dumps(data,allow_nan=False))
    (root/"index.html").write_text(html)


def publish(root,name):
    paths=[root/(s+".png") for s in ("base","steep")]
    files=[root/n for n in FILES+["files-foil.json","summary.csv"]]
    files.extend(root/(s+suffix) for s in CASES for suffix in (".mp4",".png"))
    subprocess.run(["tools/gallery.sh","add","foil-"+name,*paths,
                    "--title","18　一枚のヒレで進む","--labels","迎角20°","迎角40°",
                    "--note","上下動と回転で生じる渦。振幅・周波数・迎角を変えて、推力と入力を比べる。",
                    "--settings","D2Q9  ／  Re 150  ／  16往復  ／  22条件",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/flume/foil.py {name} restore",
                    "--attach",*(p for p in files if p not in paths)],check=True)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args=parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root=Path("target/windows-link/Foil-"+args.name)
    if args.action=="fetch":
        fetch_inputs(root)
        analyse(root)
    elif args.action=="report":
        analyse(root)
        movie(root)
        page(root)
    elif args.action=="restore":
        restore_files(root,root,["foil-"+args.name])
        page(root)
    else:
        publish(root,args.name)
