"""DXR primary visibility. Rebuild the offline report with the standard library."""
import argparse
import base64
import csv
import hashlib
import json
from pathlib import Path
import re
import struct
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import TRACES, ffmpeg, require, restore_files, retrieve, stats, transfer, write_csv

SCENES = ("body","wind","canopy","trail","street")
MODES = ("BASE","BUILD","REFIT")
STAGES = ("fixed","pose","plants","cards","animals","top","trace")
PIXELS = 3840*2160


def ticks(scene):
    if scene=="street":
        return [80,331]
    return [20,251 if scene=="wind" else 165]


def fetch(root, scene):
    names, get = [], []
    for mode in MODES:
        tag = f"{scene}-{mode}"
        get.append(tag+".csv")
        get.extend(tag+"/"+f for f in ("render.txt","frames.csv","device.txt"))
        names.extend(tag+"/"+f for f in (*TRACES,"input.scene"))
        for tick in ticks(scene):
            stem = f"{tag}/{tick:04}.png"
            (get if mode=="REFIT" else names).append(stem)
            if mode!="BASE":
                get.append(stem+".probes")
                for label in ("normal","object","range","local"):
                    (get if mode=="REFIT" else names).append(stem+"."+label+".png")
    retrieve(root,"experiments/"+root.name+"/",scene,get+names,get)

    # When a tie between triangles changes a byte, retain both views for a pixel count.
    items = json.loads((root/f"files-{scene}.json").read_text())
    others = [k for k in names if "-BUILD/" in k and ".png." in k
              and items[k]["sha256"]!=items[k.replace("-BUILD/","-REFIT/")]["sha256"]]
    retrieve(root,"experiments/"+root.name+"/",scene,get+names,others)


def compare(a,b):
    def rgb(file):
        data=ffmpeg("-i",file,"-f","rawvideo","-pix_fmt","rgb24","-")
        require(len(data)==3*PIXELS,file)
        return data
    x,y=rgb(a),rgb(b)
    changed=0
    for i in range(0,len(x),3840*3):
        if x[i:i+11520]!=y[i:i+11520]:
            changed+=sum(x[j:j+3]!=y[j:j+3] for j in range(i,i+11520,3))
    return changed


def verify(root, scenes=SCENES):
    summary, shots, memory, series, probes = [],[],{},[],{}
    saved = root/"probes.json"
    stored = json.loads(saved.read_text()) if saved.exists() else {}
    def probe(stem):
        path = root/(stem+".probes")
        if path.is_file():
            data = path.read_bytes()
        else:
            data = base64.b64decode(stored[stem],validate=True)
            require(hashlib.sha256(data).hexdigest()==items[stem+".probes"]["sha256"],stem)
        probes[stem] = base64.b64encode(data).decode()
        return data
    for scene in scenes:
        items=json.loads((root/f"files-{scene}.json").read_text())
        expected={}
        for mode in MODES:
            tag=f"{scene}-{mode}"
            def same(key,value):
                require(expected.setdefault(key,value)==value,(tag,key))
            def digest(path):
                return items[f"{tag}/{path}"]["sha256"]
            for path,item in items.items():
                if path.startswith(tag+"/") or path==tag+".csv":
                    if (root/path).exists():
                        transfer["check"](root/path,item)
            require(digest("input.scene")==transfer["digest"](root/(scene+".scene")),tag)
            for name in TRACES:
                same(name,digest(name))
            for tick in ticks(scene):
                same(tick,digest(f"{tick:04}.png"))
            device=(root/tag/"device.txt").read_text().strip()
            require(device.startswith("3840x2160 / MSAA 2 / mirror 4 / NVIDIA GeForce RTX 4070 Ti SUPER / Direct3D 12"),device)
            conf=(root/tag/"render.txt").read_text()
            flag="" if mode=="BASE" else " DXR_"+mode
            require(f"diagnostics=GPU_STAGES{flag} MIRROR_1080 MSAA_2\n" in conf,tag)
            same("conf",re.sub(r"primary_dxil=.*\n","",conf.replace(flag,"") if flag else conf))
            with (root/tag/"frames.csv").open() as f:
                frames=list(csv.DictReader(f))
            n={"wind":480,"street":360}.get(scene,180)
            require(len(frames)==n,tag)
            same("road",[row["road_reused"] for row in frames])
            with (root/(tag+".csv")).open() as f:
                log=list(csv.reader(f))
            def records(name):
                return [line[1:] for line in log if line and line[0]==name]
            rays,spans=records("ray"),records("span")
            trial=dict(scene=scene,mode=mode)
            if mode=="REFIT":
                for tick in ticks(scene):
                    shot=root/tag/f"{tick:04}.png"
                    for suffix in ("",".local.png",".range.png",".normal.png",".object.png"):
                        with Path(str(shot)+suffix).open("rb") as f:
                            require(f.read(24)[16:24]==struct.pack(">II",3840,2160),shot)
            first=0.
            initial=0.
            if mode!="BASE":
                tier,sm,refit=map(int,records("dxr")[0])
                require(tier>=11 and sm>=101 and refit==int(mode=="REFIT"),tag)
                same("dxil",re.search(r"primary_dxil=(\w+)",conf)[1])
                require(len(spans)==len(rays)==n and len(records("coverage"))==2,tag)
                allocations={name:int(size) for name,_,size in records("memory")}
                geom={name:int(length) for name,length,_,_ in records("tree")}
                require(set(allocations)==set("indices positions fixed plants cards animals instances top scratch hits readback clock".split()) and len(geom)==5,tag)
                require(memory.setdefault(mode,dict(alloc=allocations,tri=geom))==dict(alloc=allocations,tri=geom),tag)
                same("triangles",geom)
                first=float(rays[0][1])
                initial=round(sum(map(float,rays[0][3:7])),6)
            else:
                require(not rays and not spans and not records("memory"),tag)
            timed=[]
            for i,frame in enumerate(frames):
                require(int(frame["tick"])==i and int(frame["warmup"])==int(i<24),tag)
                raster=float(frame["gpu_ms"])
                duration=raster
                stages=[0.]*len(STAGES)
                if mode!="BASE":
                    require(int(spans[i][0])==int(rays[i][0])==i,tag)
                    stages=list(map(float,rays[i][1:]))
                    duration,gap=map(float,spans[i][1:])
                    require(len(stages)==len(STAGES) and min(stages)>=0 and stages[-1]>0 and
                            gap>=0 and abs(duration-raster-gap-sum(stages))<.0001,(tag,i,"timestamps"))
                # Ignore warmup and three frames starting at each PNG capture.
                if i<24 or any(0<=i-t<3 for t in ticks(scene)):
                    continue
                sample=dict(scene=scene,mode=mode,tick=i,raster=raster,total=duration,
                            update=round(sum(stages[2:6]),6),extra=round(duration-raster,6),
                            **dict(zip(STAGES,stages)))
                timed.append(sample)
            series.extend(timed)
            trial.update(frames=len(timed),initial=first,initial_dynamic=initial)
            for key in ("total","raster","update","extra",*STAGES):
                trial[key],trial[key+"_p95"]=stats([v[key] for v in timed])
            summary.append(trial)
            if mode!="REFIT":
                continue
            for tick,coverage in zip(ticks(scene),records("coverage"),strict=True):
                t,near,material,centre,*bins=coverage
                require(int(t)==tick and sum(map(int,bins))==PIXELS and len(bins)==39,(tag,tick))
                stem=f"{tag}/{tick:04}.png"
                ref=probe(stem)
                old=probe(stem.replace("REFIT","BUILD"))
                require(len(ref)==len(old)==480*270*4,stem)
                points=struct.unpack("<129600I",ref)
                mid=points[135*480+240]
                require(mid>>24==int(material) and abs((mid&0xffffff)/10000-float(centre))<.00006,stem)
                require(all(v>>24<=38 and bool(v>>24)==bool(v&0xffffff) for v in points),stem)
                diffs={}
                for kind in ("object","normal","range","local"):
                    a=stem+"."+kind+".png"
                    b=a.replace("REFIT","BUILD")
                    diffs[kind]=0 if items[a]["sha256"]==items[b]["sha256"] else compare(root/a,root/b)
                samples=sum(a!=b[0] for a,b in zip(points,struct.iter_unpack("<I",old),strict=True))
                require(max(diffs.values())<PIXELS*.001 and samples<130,(stem,"review hit discrepancy"))
                shots.append(dict(scene=scene,tick=tick,stem=stem,near=float(near),centre=float(centre),
                                  coverage=round(100*(1-int(bins[0])/PIXELS),4),samples=samples,**diffs))
    write_csv(root/"summary.csv",summary)
    write_csv(root/"samples.csv",series)
    write_csv(root/"shots.csv",shots)
    (root/"memory.json").write_text(json.dumps(memory,indent=2))
    (root/"probes.json").write_text(json.dumps(probes))
    print(len(series),"timed frames,",len(shots),"shots")


def page(root):
    def table(name):
        with (root/name).open() as f:
            return list(csv.DictReader(f))
    probes=json.loads((root/"probes.json").read_text())
    data=dict(shots=table("shots.csv"),summary=table("summary.csv"),
              memory=json.loads((root/"memory.json").read_text()),
              probes={k:v for k,v in probes.items() if "-REFIT/" in k})
    html=Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(html.replace("__DATA__",json.dumps(data,allow_nan=False)))


def publish(root,name):
    hero=[root/"body-REFIT/0020.png.object.png",root/"street-REFIT/0331.png.normal.png"]
    files=[root/"revision.txt",root/"compiler.txt"]
    for pattern in ("*.json","*.scene","*-*/render.txt","*-*/*.png",
                    "*-*/frames.csv","*-*/device.txt","*.csv"):
        files.extend(sorted(root.glob(pattern)))
    subprocess.run(["tools/gallery.sh","add","dxr-"+name,*hero,
                    "--title","09　光線が最初に触れるもの","--labels","体の部位","面の向き",
                    "--note","水面を取り払い、光線が捉えた物体・距離・法線を同じ瞬間の風景と見比べる。",
                    "--settings","DXR 1.1  ／  4K  ／  1画素1本",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/ray-report.py {name} restore",
                    "--attach",*(f for f in files if f not in hero)],check=True)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args=parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root=Path("target/windows-link/DXR-"+args.name)
    if args.action=="restore":
        restore_files(root,root,["dxr-"+args.name])
        return page(root)
    if args.action=="publish":
        return publish(root,args.name)
    if args.action=="fetch":
        for scene in SCENES:
            fetch(root,scene)
    verify(root)
    if args.action=="report":
        page(root)


if __name__=="__main__":
    main()
