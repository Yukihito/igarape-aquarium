"""Compare depth maps and finite-disc sunlight on the same road receivers."""
import argparse
import csv
import json
import math
from pathlib import Path
import re
import struct
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import TRACES, ffmpeg, require, restore_files, retrieve, stats, transfer, write_csv

MODES = ("BASE", "HI", "MAP", "1", "4", "16")
CROPS = dict(walk=(2056,1056), legs=(2056,1056), body=(1064,1816), canopy=(1392,216))
TICKS = (20,90,165)
FRAMES = 180


def modes(scene):
    if scene == "canopy-clip":
        return ("BASE", "1", "4", "16")
    return ("BASE", "4", "16") if scene.endswith("-clip") else MODES


def groups(scene):
    keys = modes(scene)
    for i in range(0,len(keys),3):
        yield scene+str(i//3), keys[i:i+3]


def fetch(root, scene):
    clip = scene.endswith("-clip")
    for part, keys in groups(scene):
        names, get = [], []
        for mode in keys:
            tag = f"{scene}-{mode}"
            get.append(tag+".csv")
            get.extend(tag+"/"+f for f in ("render.txt","frames.csv","device.txt"))
            for f in (*TRACES,"input.scene"):
                keep = not clip and mode=="BASE" and f in ("animals.csv","selection.csv")
                (get if keep else names).append(tag+"/"+f)
            for tick in TICKS if clip else TICKS[:1]:
                (names if clip and tick==20 else get).append(f"{tag}/{tick:04}.png")
            if clip:
                get.append(tag+"/wire.bgra")
        retrieve(root,"experiments/"+root.name+"/",part,get+names,get)


def table(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def frame(root, scene, mode, tick):
    folder = scene if tick==20 else scene+"-clip"
    return root/f"{folder}-{mode}"/f"{tick:04}.png"


def verify(root, scenes=CROPS, clips=True):
    summaries, series, memory = [], [], {}
    for scene in scenes:
        expected = {}
        def same(key, value):
            require(expected.setdefault(key,value)==value,(scene,key))
        for run in (scene,scene+"-clip") if clips else (scene,):
            clip = run!=scene
            for part, keys in groups(run):
                items = json.loads((root/f"files-{part}.json").read_text())
                for key,item in items.items():
                    require(item["windows"].endswith("/"+key),key)
                    if (root/key).is_file():
                        transfer["check"](root/key,item)
                for mode in keys:
                    tag = f"{run}-{mode}"
                    folder = root/tag
                    def digest(name):
                        return items[tag+"/"+name]["sha256"]
                    require(digest("input.scene")==transfer["digest"](root/(run+".scene")),tag)
                    for key in TRACES:
                        same(key,digest(key))
                    same(("image",mode),digest("0020.png"))
                    for tick in TICKS if clip else TICKS[:1]:
                        path = frame(root,scene,mode,tick)
                        with path.open("rb") as f:
                            require(f.read(24)[16:24]==struct.pack(">II",3840,2160),path)
                    device = (folder/"device.txt").read_text().strip()
                    require(device.startswith("3840x2160 / MSAA 2 / mirror 4 / NVIDIA GeForce RTX 4070 Ti SUPER / Direct3D 12"),device)
                    same("device",device)
                    conf = (folder/"render.txt").read_text()
                    dxr = mode not in ("BASE","HI")
                    flag = " PEN_"+mode if dxr else ""
                    end = " SUN_2" if mode=="HI" else ""
                    if clip:
                        end+=" CLIP_"+("LEGS" if scene=="walk" else scene.upper())
                    flags = f"diagnostics=GPU_STAGES{flag} MIRROR_1080 MSAA_2{end}\n"
                    require(flags in conf,conf)
                    same("settings",re.sub(r"((receiver|penumbra|live)_dxil|input)=.*\n","",conf.replace(flags,"")))
                    if dxr:
                        for key in ("receiver_dxil","penumbra_dxil","live_dxil"):
                            same(key,re.search(key+r"=(\w+)",conf)[1])
                    frames = table(folder/"frames.csv")
                    same("cache",[r["road_reused"] for r in frames])
                    with (root/(tag+".csv")).open() as f:
                        log = list(csv.reader(f))
                    def records(name):
                        return [r[1:] for r in log if r and r[0]==name]
                    rays = records("ray")
                    header,*times = records("passes")
                    require(len(frames)==len(times)==FRAMES and len(rays)==(FRAMES if dxr else 0),tag)
                    sun = 4096 if mode=="HI" else 2048
                    w,h,size,atlas,tile,film = map(int,records("lighting")[0])
                    require((w,h,atlas,tile)==(sun,sun,1152,384),tag)
                    if dxr:
                        tier,sm,refit = map(int,records("dxr")[0])
                        require(tier>=11 and sm>=101 and refit==1,tag)
                        same("geometry",records("tree"))
                        alloc = {name:int(size) for name,_,size in records("memory")}
                        require({"animals","fixed","plants","cards","scratch"}<=alloc.keys(),tag)
                        require(memory.setdefault("alloc",alloc)==alloc,tag)
                    if clip:
                        continue
                    timed = []
                    for i,row in enumerate(frames):
                        require(int(row["tick"])==i and int(row["warmup"])==int(i<24),tag)
                        total = float(row["gpu_ms"])
                        parts = dict(zip(header,map(float,times[i]),strict=True))
                        require(all(v>=0 and math.isfinite(v) for v in parts.values()) and
                                abs(sum(parts.values())-total)<.00002,(tag,i))
                        stages = [0.]*7
                        if dxr:
                            stages = list(map(float,rays[i][1:]))
                            require(int(rays[i][0])==i and len(stages)==7 and min(stages)>=0 and
                                    stages[-1]>0 and sum(stages)<=parts["pavement"]+.00002,(tag,i))
                        if i>=24:
                            timed.append(dict(scene=scene,mode=mode,tick=i,total=total,shadow=parts["shadow"],
                                              update=round(sum(stages[:-1]),6),road=parts["pavement"],
                                              draw=round(parts["pavement"]-sum(stages[:-1]),6)))
                    series.extend(timed)
                    item = dict(scene=scene,mode=mode,frames=len(timed))
                    for key in ("total","shadow","update","road","draw"):
                        item[key],item[key+"_p95"]=stats([r[key] for r in timed])
                    summaries.append(item)
    if clips:
        write_csv(root/"summary.csv",summaries)
        write_csv(root/"series.csv",series)
        (root/"memory.json").write_text(json.dumps(memory,indent=2))
    return summaries


def movie(root, scene):
    x,y = CROPS[scene]
    keys = modes(scene+"-clip")
    args, gray = [], {}
    size = 512*288
    for mode in keys:
        clip = root/f"{scene}-clip-{mode}/wire.bgra"
        require(clip.stat().st_size==FRAMES*size*4,clip)
        with clip.open("rb") as frames:
            for tick in TICKS:
                frames.seek(size*4*tick)
                ref = frame(root,scene,mode,tick)
                require(ffmpeg("-i",ref,"-vf",f"crop=512:288:{x}:{y}","-pix_fmt","bgra",
                               "-f","rawvideo","-")==frames.read(size*4),(clip,tick))
        source = ["-f","rawvideo","-pixel_format","bgra","-video_size","512x288",
                  "-framerate","60","-i",clip]
        gray[mode] = ffmpeg(*source,"-pix_fmt","gray","-f","rawvideo","-")
        args.extend(source)
    # One stream keeps every crop on exactly the same frame, even when scrubbing.
    layout = ("hstack=inputs=3" if len(keys)==3 else
              "[0:v][1:v]hstack=2[top];[2:v][3:v]hstack=2[bottom];[top][bottom]vstack=2")
    ffmpeg(*args,"-filter_complex",layout+",format=yuv420p","-c:v","libx264",
           "-preset","fast","-crf","10","-movflags","+faststart",root/(scene+".mp4"))
    # Change in signed luminance error against 16 rays. Motion and differences
    # in edge shape also contribute, so this is not a pure noise estimate.
    ref = gray["16"]
    result = []
    for mode in keys[:-1]:
        prev = None
        errors,changes = [],[]
        for i in range(FRAMES):
            sl = slice(i*size,(i+1)*size)
            delta = [a-b for a,b in zip(gray[mode][sl],ref[sl],strict=True)]
            errors.append(sum(map(abs,delta))/size)
            if prev is not None:
                changes.append(sum(abs(a-b) for a,b in zip(delta,prev))/size)
            prev = delta
        result.append(dict(scene=scene,mode=mode,mae=round(sum(errors)/len(errors),5),
                           change=round(sum(changes)/len(changes),5),change95=stats(changes)[1]))
    write_csv(root/(scene+"-motion.csv"),result)


def areas(root, scene):
    x,y = CROPS[scene]
    rows = []
    for tick in TICKS:
        for key in (MODES if tick==20 else modes(scene+"-clip")):
            if key=="BASE":
                continue
            # Unsigned difference per RGB channel before any video compression.
            rgb = ffmpeg("-i",frame(root,scene,"BASE",tick),"-i",frame(root,scene,key,tick),
                         "-filter_complex","[0]format=gbrp[a];[1]format=gbrp[b];[a][b]blend=all_mode=difference",
                         "-pix_fmt","rgb24","-f","rawvideo","-")
            require(len(rgb)==3840*2160*3,key)
            box = b"".join(rgb[i:i+512*3] for i in ((3840*j+x)*3 for j in range(y,y+288)))
            rows.append(dict(scene=scene,mode=key,tick=tick,full=round(sum(rgb)/len(rgb),6),
                             crop=round(sum(box)/len(box),6),peak=max(box)))
    write_csv(root/(scene+"-areas.csv"),rows)


def heights(root):
    # Measure the same swimmer as item 4 against the same terrain function.
    exe = root/"shadow-height"
    subprocess.run(["cargo","build","--release","--offline","--locked","--lib",
                    "--no-default-features","--features","asase"],check=True)
    subprocess.run(["rustc","-C","lto=thin","-O","--edition","2024",
                    Path(__file__).with_name("shadow-height.rs"),
                    "--extern","igarape=target/release/libigarape.rlib","-L","target/release/deps",
                    "-o",exe],check=True)
    with (root/"body-BASE/animals.csv").open("rb") as src, (root/"height.csv").open("wb") as dst:
        subprocess.run([exe],stdin=src,stdout=dst,check=True)


def profiles(root):
    # Average seven rows around y=336 on the painted line to reduce asphalt grain.
    rows = [dict(x=1392+i) for i in range(512)]
    for mode in ("BASE","1","4","16"):
        y = ffmpeg("-i",frame(root,"canopy",mode,20),"-vf","crop=512:7:1392:333",
                   "-pix_fmt","gray","-f","rawvideo","-")
        require(len(y)==7*512,mode)
        for i,row in enumerate(rows):
            row[mode] = round(sum(y[i::512])/7,2)
    write_csv(root/"line.csv",rows)


def page(root):
    data = dict(profile=table(root/"line.csv"),summary=table(root/"summary.csv"),height=table(root/"height.csv"),
                motion=sum((table(root/(s+"-motion.csv")) for s in CROPS),[]),
                areas=sum((table(root/(s+"-areas.csv")) for s in CROPS),[]),
                memory=json.loads((root/"memory.json").read_text())["alloc"])
    html = Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(html.replace("__DATA__",json.dumps(data,allow_nan=False)))



def publish(root,name):
    hero = [frame(root,"body",mode,90) for mode in ("BASE","16")]
    files = [root/"revision.txt",root/"compiler.txt",*(root/(s+".mp4") for s in CROPS)]
    for pattern in ("*.json","*.scene","*-*/render.txt","*-*/*.png","*-*/*.csv","*-*/device.txt","*.csv"):
        files.extend(sorted(root.glob(pattern)))
    subprocess.run(["tools/gallery.sh","add","penumbra-"+name,*hero,
                    "--title","12　影の距離","--labels","現行","太陽へ16本",
                    "--note","三葉虫の脚から枝先まで。小さな円盤に向けて光をたどり、砂底に並ぶ棘と、白線を渡る木漏れ日を比べる。",
                    "--settings","DXR 1.1  ／  4K  ／  太陽の視直径 0.53°",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/penumbra-report.py {name} restore",
                    "--attach",*(f for f in files if f not in hero)],check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args = parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root = Path("target/windows-link/Penumbra-"+args.name)
    if args.action=="restore":
        restore_files(root,root,["penumbra-"+args.name])
        verify(root)
        return page(root)
    if args.action=="publish":
        return publish(root,args.name)
    if args.action=="fetch":
        for scene in CROPS:
            fetch(root,scene)
            fetch(root,scene+'-clip')
    verify(root)
    if args.action=="report":
        profiles(root)
        heights(root)
        for scene in CROPS:
            areas(root,scene)
            movie(root,scene)
        page(root)


if __name__=="__main__":
    main()
