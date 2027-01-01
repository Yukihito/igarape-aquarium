"""Rebuild the three-dimensional swimming observations from lab-frame poses and local water samples."""
import argparse
import base64
import csv
import json
import math
from pathlib import Path
import re
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0,str(HERE.parent))
from observation import require, restore_files, retrieve, transfer, write_csv

PLAN={}
for line in (HERE/"swims.txt").read_text().splitlines():
    name,*config=line.split()
    require(re.fullmatch("[a-z_]+",name) and name not in PLAN and len(config)==9,name)
    PLAN[name]=list(map(float,config))
MAIN=[s for s,config in PLAN.items() if config[-1]]
GROUPS=dict(motion=["revision.txt"]+[s+".csv" for s in MAIN]+[s+".uv" for s in MAIN],
            checks=[s+".csv" for s in PLAN if s not in MAIN])


for line in (HERE/"timing.txt").read_text().splitlines():
    name,*config=line.split()
    require(name not in PLAN and name in ["repeat"]+[s+"_dt" for s in MAIN],name)
    PLAN[name]=list(map(float,config))
GROUPS["timing"]=["repeat.csv"]+[s+"_dt.csv" for s in MAIN]


def inventory(group):
    return GROUPS[group]+(["repeat.uv"] if group=="timing" else [])


def fetch(root,timing):
    for group,files in GROUPS.items():
        job="Swim-"+timing if group=="timing" else root.name
        retrieve(root,"experiments/"+job+"/",group,inventory(group),files)


def read(root,key):
    d,rate,*_=PLAN[key]
    with (root/(key+".csv")).open() as stream:
        log=[{k:float(v) for k,v in r.items()} for r in csv.DictReader(stream)]
    require(len(log)==181,key)
    for i,r in enumerate(log):
        require(all(math.isfinite(x) for x in r.values()) and r["gpu_ms"]>0
                and r["beat"]==i/20 and r["tick"]==round(i*d*rate/6)
                and abs(r["port"]+r["starboard"]+r["tail"]-r["thrust"])<1e-5,
                (key,i))
    return log


def validate(log):
    for a,b in zip(log,log[1:]):
        # C++ outputs forces in the frame at the midpoint of the last lattice step.
        # Check translation via the rotation-invariant magnitude of the impulse.
        require(max(abs(b[q]-a[q]-a[v]/6) for q,v in zip(("x","y","yaw"),"uvw"))<2e-6,
                "body drift")
        require(abs(math.hypot(b["thrust"],b["side"])-780*math.hypot(
                    b["u"]-a["u"],b["v"]-a["v"]))<.0001 and
                abs(b["moment"]-17100*(b["w"]-a["w"]))<.0001,"impulse")


def analyse(root):
    manifest={}
    for group,files in GROUPS.items():
        info=json.loads((root/f"files-{group}.json").read_text())
        require(set(info)==set(inventory(group)),group)
        for name in files:
            transfer["check"](root/name,info[name])
        manifest.update(info)
    require(manifest["repeat.uv"]["sha256"]==manifest["wave.uv"]["sha256"],"repeat field")
    logs={key:read(root,key) for key in PLAN}
    for key in MAIN:
        d,rate,*controls,save=PLAN[key]
        require(PLAN[key+"_dt"]==[d,45,*controls,0] and PLAN[key+"_fine"]==[6,rate,*controls,0]
                and manifest[key+".uv"]["size"]==181*52*24*12*4,key)
    for a,b in (("wave","repeat"),("step","wave_dt")):
        require(PLAN[a]==PLAN[b] and all(r[k]==s[k] for r,s in zip(logs[a],logs[b])
                for k in r if k!="gpu_ms"),"repeat "+a)
    for suffix in ("","_fine","_dt"):
        for a,b in zip(logs["left"+suffix],logs["right"+suffix]):
            require(max(abs(a["yaw"]+b["yaw"]),abs(a["x"]-b["x"]),
                        abs(a["y"]+b["y"]-24))<1e-5,"mirror")
        for key in ("wave","long","short","sync","back","glide","brake"):
            require(all(abs(r["yaw"])<1e-5 for r in logs[key+suffix]),"symmetry")
        for key,base in (("glide","wave"),("brake","wave"),("rudder","wave"),("bank","right")):
            require(all(a[q]==b[q] for a,b in zip(logs[key+suffix][:101],logs[base+suffix])
                        for q in ("x","y","yaw","u","v","w")),"pre-ramp")
    rows={}
    for key,log in logs.items():
        validate(log)
        end=log[-1]
        rows[key]=dict(name=key,d=PLAN[key][0],rate=PLAN[key][1],advance=35-end["x"],
                       right_deg=-math.degrees(end["yaw"]),after6=log[120]["x"]-end["x"],
                       work=sum(r["power"] for r in log[1:])/6,
                       gpu_ms=round(sum(r["gpu_ms"] for r in log[1:]),3))
    write_csv(root/"summary.csv",list(rows.values()))
    return rows,logs


def page(root):
    rows,logs=analyse(root)
    cases={}
    for key in MAIN:
        fields=("x","y","yaw","forward","thrust","moment","power")
        cases[key]=dict(plan=PLAN[key],track=[[r[f] for f in fields] for r in logs[key]])
        # Independent scripts keep file:// viewing possible without loading all 12 volumes.
        data=base64.b64encode((root/(key+".uv")).read_bytes()).decode("ascii")
        (root/(key+".js")).write_text(f'volume("{key}","{data}")\n')
    content=json.dumps(dict(cases=cases,rows=rows),allow_nan=False)
    (root/"index.html").write_text((HERE/"swim.html").read_text().replace("__DATA__",content))


def stills(root):
    browser="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
    with tempfile.TemporaryDirectory(dir="target") as profile:
        for key in ("wave","right"):
            image=root/(key+".png")
            subprocess.run([browser,"--headless","--disable-background-networking","--disable-extensions",
                            "--no-first-run","--user-data-dir="+str(Path(profile).resolve()),
                            "--window-size=1280,900","--virtual-time-budget=4000",
                            "--screenshot="+str(image.resolve()),
                            (root/"index.html").resolve().as_uri()+"#"+key],check=True)
            require(image.stat().st_size>50000,"empty swimmer screenshot")


def publish(root,name):
    analyse(root)
    files=[root/n for group,files in GROUPS.items() for n in files+[f"files-{group}.json"]]
    subprocess.run(["tools/gallery.sh","add","swim-"+name,root/"wave.png",root/"right.png",
                    "--title","19　全身の遊泳","--labels","頭から尾へ","右を弱く漕ぐ",
                    "--note","静水からの漕ぎ出し。13対のヒレの波と尾扇を変え、流速と進路を同時に観察。",
                    "--settings","D3Q19  ／  9周期  ／  12条件 × 3設定 ＋ 再試行2回",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/flume/swim.py {name} restore",
                    "--attach",*files,root/"summary.csv"],check=True)


if __name__=="__main__":
    parser=argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    parser.add_argument("--timing")
    args=parser.parse_args()
    timing=args.timing or args.name+"-dt"
    for name in (args.name,timing):
        require(re.fullmatch("[A-Za-z0-9_-]+",name),"invalid name")
    root=Path("target/windows-link/Swim-"+args.name)
    if args.action=="fetch":
        fetch(root,timing)
        analyse(root)
    elif args.action=="report":
        page(root)
        stills(root)
    elif args.action=="restore":
        restore_files(root,root,["swim-"+args.name])
        page(root)
    else:
        publish(root,args.name)
