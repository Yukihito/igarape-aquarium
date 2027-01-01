"""Compare the same 4K surface with two mirror sizes and two DXR ray counts."""
import argparse
import csv
import json
import math
from pathlib import Path
import re
import runpy
import struct
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import TRACES, ffmpeg, require, restore_files, retrieve, stats, transfer, write_csv

MODES = ("BASE", "HI", "1", "4")
TICKS = {"bank": [22,145,173], "street": [80,331], "timing": [20], "wind": [20,251,378,479]}
FRAMES = dict(bank=240, street=360, timing=480, wind=480)
STRIP = 512*224
CROP = "crop=512:224:2496:480"


def fetch(root, scene):
    names, get = [], []
    for mode in MODES:
        tag = f"{scene}-{mode}"
        get.append(tag+".csv")
        get.extend(tag+"/"+f for f in ("render.txt","frames.csv","device.txt"))
        names.extend(tag+"/"+f for f in (*TRACES,"input.scene"))
        for tick in TICKS[scene]:
            (names if scene=="timing" else get).append(f"{tag}/{tick:04}.png")
        if scene=="wind":
            get.append(tag+"/wire.bgra")
    retrieve(root,"experiments/"+root.name+"/",scene,get+names,get)


def verify(root):
    summary, series, memory = [], [], {}
    signatures = {}
    for scene,ticks in TICKS.items():
        items = json.loads((root/f"files-{scene}.json").read_text())
        expected = {}
        for mode in MODES:
            tag = f"{scene}-{mode}"
            ray = mode in ("1","4")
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
            for tick in ticks:
                if scene=="timing":
                    signatures[mode]=digest("0020.png")
                else:
                    png = root/tag/f"{tick:04}.png"
                    with png.open("rb") as f:
                        require(f.read(24)[16:24]==struct.pack(">II",3840,2160),png)
                    if scene=="wind" and tick==20:
                        require(signatures[mode]==digest("0020.png"),tag)
            device = (root/tag/"device.txt").read_text().strip()
            require(device.startswith("3840x2160 / MSAA 2 / mirror 4 / NVIDIA GeForce RTX 4070 Ti SUPER / Direct3D 12"),device)
            conf = (root/tag/"render.txt").read_text()
            h = 2160 if mode=="HI" else 1080
            flag = " REFLECT_"+mode if ray else ""
            clip = " MIRROR_CLIP" if scene=="wind" else ""
            flags = f"diagnostics=GPU_STAGES{flag} MIRROR_{h}{clip} MSAA_2\n"
            require(flags in conf,(tag,conf))
            if ray:
                for name in ("reflection","fullscreen"):
                    key = name+"_dxil"
                    require(len(set(re.findall(key+r"=(\w+)",conf)))==1,key)
                    same(key,re.search(key+r"=(\w+)",conf)[1])
            same("settings",re.sub(r"(reflection|fullscreen)_dxil=.*\n","",conf.replace(flags,"")))
            with (root/tag/"frames.csv").open() as f:
                frames = list(csv.DictReader(f))
            same("road",[row["road_reused"] for row in frames])
            with (root/(tag+".csv")).open() as f:
                log = list(csv.reader(f))
            def records(key):
                return [row[1:] for row in log if row and row[0]==key]
            rays = records("ray")
            header,*passes = records("passes")
            require(len(frames)==len(passes)==FRAMES[scene] and len(rays)==len(frames)*ray,tag)
            layout, = records("mirror")
            require(list(map(int,layout[:4]))==[h*16//9,h,4,4],tag)
            allocations = {name:int(size) for name,_,size in records("memory")}
            allocations["mirror"] = int(layout[-1])
            require(memory.setdefault(mode,allocations)==allocations,tag)
            if ray:
                tier,sm,refit = map(int,records("dxr")[0])
                require(tier>=11 and sm>=101 and refit==1 and "animals" not in allocations,tag)
                require(set(r[0] for r in records("tree"))=={"fixed","plants","cards","top"},tag)
                same("geometry",records("tree"))
            timed = []
            for i,row in enumerate(frames):
                gpu = float(row["gpu_ms"])
                require(int(row["tick"])==i and int(row["warmup"])==int(i<24),tag)
                groups = dict(zip(header,map(float,passes[i]),strict=True))
                require(all(math.isfinite(v) and v>=0 for v in groups.values()) and
                        abs(sum(groups.values())-gpu)<.00002, (tag,i))
                stages = [0.]*7
                if ray:
                    require(int(rays[i][0])==i,tag)
                    stages = list(map(float,rays[i][1:]))
                    require(len(stages)==7 and min(stages)>=0 and stages[-1]>0 and
                            sum(stages)<=groups["resolve"]+.00002,(tag,i))
                if scene=="wind" or i<24 or any(0<=i-t<3 for t in ticks):
                    continue
                timed.append(dict(scene=scene,mode=mode,tick=i,total=gpu,mirror=groups["mirror"],
                                  update=round(sum(stages[:-1]),6),trace=stages[-1],
                                  dxr=round(sum(stages),6),film=groups["film"]))
            if timed:
                trial = dict(scene=scene,mode=mode,frames=len(timed))
                for key in ("total","mirror","update","trace","dxr","film"):
                    trial[key],trial[key+"_p95"] = stats([v[key] for v in timed])
                summary.append(trial)
                series.extend(timed)
    require(len(set(signatures.values()))==4,signatures)
    write_csv(root/"series.csv",series)
    write_csv(root/"summary.csv",summary)
    (root/"memory.json").write_text(json.dumps(memory,indent=2))


def areas(root):
    # Identical windows in screen space across all four modes. Retain the
    # maximum absolute RGB change per pixel before any scaling or compression.
    rows = []
    for scene,ticks,x,y in (("bank",[145,173],2260,930),("wind",[20,251,378],2496,480)):
        for tick in ticks:
            rgb = {}
            for mode in MODES:
                png = root/f"{scene}-{mode}/{tick:04}.png"
                rgb[mode] = ffmpeg("-i",png,"-vf",f"crop=512:224:{x}:{y}",
                                   "-pix_fmt","rgb24","-f","rawvideo","-")
                require(len(rgb[mode])==3*STRIP,png)
            for a,b in (("BASE","HI"),("BASE","4"),("HI","4"),("1","4")):
                diff = bytes(abs(i-j) for i,j in zip(rgb[a],rgb[b],strict=True))
                changes = [max(diff[i:i+3]) for i in range(0,len(diff),3)]
                rows.append(dict(scene=scene,tick=tick,x=x,y=y,a=a,b=b,
                                 mean=round(sum(changes)/STRIP,4),
                                 percent=round(100*sum(v>=8 for v in changes)/STRIP,4)))
    write_csv(root/"areas.csv",rows)


def pictures(root):
    contrast = runpy.run_path(str(Path(__file__).with_name("mirror-report.py")))["wire_contrast"]
    args, metrics = [], []
    for mode in MODES:
        raw = root/f"wind-{mode}/wire.bgra"
        require(raw.stat().st_size==STRIP*4*480,raw)
        args.extend(["-f","rawvideo","-pixel_format","bgra","-video_size","512x224",
                     "-framerate","60","-i",raw])
        with raw.open("rb") as stream:
            for tick in TICKS["wind"]:
                stream.seek(tick*4*STRIP)
                frame = stream.read(4*STRIP)
                png = raw.parent/f"{tick:04}.png"
                pixels = ffmpeg("-i",png,"-vf",CROP,"-pix_fmt","bgra","-f","rawvideo","-")
                require(pixels==frame,(mode,tick))
                if tick==20:
                    fine = contrast(frame)
        # Work on uncompressed 8-bit luma. Changes include actual wave motion.
        luma = ffmpeg(*args[-10:],"-vf","format=gray","-pix_fmt","gray","-f","rawvideo","-")
        require(len(luma)==STRIP*480,mode)
        for name,start,end in [("quiet",1,49),("wind",206,258),("pause",261,274),("rings",352,400)]:
            area = STRIP*(end-start)
            total = count = 0
            for x,y in zip(luma[(start-1)*STRIP:(end-1)*STRIP],luma[start*STRIP:end*STRIP],strict=True):
                delta = abs(x-y)
                total += delta
                count += delta>=8
            metrics.append(dict(mode=mode,period=name,start=start,end=end-1,contrast=fine,
                                mean=round(total/area,4),percent=round(100*count/area,4)))
    write_csv(root/"wire.csv",metrics)
    graph = ("[0:v][1:v]hstack=2[a];[2:v][3:v]hstack=2[b];[a][b]vstack=2,"
             "scale=2048:896:flags=neighbor,format=yuv420p")
    ffmpeg(*args,"-filter_complex",graph,"-c:v","libx264","-crf","10","-preset","fast",
           "-movflags","+faststart",root/"wind.mp4")


def page(root):
    def table(name):
        with (root/name).open() as f:
            return list(csv.DictReader(f))
    data = dict(summary=table("summary.csv"), wire=table("wire.csv"), areas=table("areas.csv"),
                memory=json.loads((root/"memory.json").read_text()))
    html = Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(html.replace("__DATA__",json.dumps(data,allow_nan=False)))


def publish(root,name):
    hero = [root/"wind-4/0020.png",root/"bank-4/0173.png"]
    files = [root/"revision.txt",root/"compiler.txt",root/"wind.mp4"]
    for pattern in ("*.json","*.scene","*-*/render.txt","*-*/*.png",
                    "*-*/frames.csv","*-*/device.txt","*.csv"):
        files.extend(sorted(root.glob(pattern)))
    subprocess.run(["tools/gallery.sh","add","reflection-"+name,*hero,
                    "--title","10　水面から見た街","--labels","電線","草と波紋",
                    "--note","波の一つひとつに映る街を、鏡像と光線追跡で見比べる。水際の草、風がほどく電線、二つの波紋。",
                    "--settings","DXR 1.1  ／  4K  ／  鏡像2種と光線1・4本",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/reflection-report.py {name} restore",
                    "--attach",*(f for f in files if f not in hero)],check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args = parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root = Path("target/windows-link/Reflection-"+args.name)
    if args.action=="restore":
        restore_files(root,root,["reflection-"+args.name])
        verify(root)
        return page(root)
    if args.action=="publish":
        return publish(root,args.name)
    if args.action=="fetch":
        for scene in TICKS:
            fetch(root,scene)
    verify(root)
    if args.action=="report":
        areas(root)
        pictures(root)
        page(root)


if __name__=="__main__":
    main()
