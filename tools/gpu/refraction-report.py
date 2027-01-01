"""Validate and publish the underwater ray trials, including the optical maps."""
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

MODES = ("BASE", "FLAT", "1", "4")
TICKS = dict(rise=[20,95,145,231], back=[20,68,128], lip=[20,76,130], clip=[20])
FRAMES = dict(rise=264, back=156, lip=156, clip=264)


def modes(scene):
    return ("BASE", "1") if scene=="clip" else MODES


def fetch(root, scene):
    names, get = [], []
    for mode in modes(scene):
        tag = f"{scene}-{mode}"
        get.append(tag+".csv")
        get.extend(tag+"/"+f for f in ("render.txt","frames.csv","device.txt"))
        for f in (*TRACES,"input.scene"):
            keep = (tag=="rise-BASE" and f in ("selection.csv","animals.csv")) or (
                mode=="BASE" and scene in ("lip","back") and f=="contact.csv")
            (get if keep else names).append(tag+"/"+f)
        for tick in TICKS[scene]:
            stem = f"{tag}/{tick:04}.png"
            (names if scene=="clip" else get).append(stem)
            if mode in ("FLAT","1"):
                (names if scene=="clip" else get).append(stem+".object.png")
        if scene=="clip":
            get.append(tag+"/wire.bgra")
    retrieve(root,"experiments/"+root.name+"/",scene,get+names,get)


def table(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def percentile(hist, q):
    limit = math.ceil(sum(hist)*q)
    if not limit:
        return None
    for i,n in enumerate(hist):
        limit -= n
        if limit<=0:
            return i*.25


def shifts(scene,mode,row):
    tick, misses, *hist = map(int,row)
    require(len(hist)==512 and min(hist)>=0 and 0<sum(hist)+misses<=3840*2160,(scene,tick))
    result = dict(scene=scene,mode=mode,tick=tick,misses=misses)
    for key,h in (("bed",hist[:256]),("animals",hist[256:])):
        result[key] = dict(count=sum(h),p50=percentile(h,.5),p95=percentile(h,.95),
                           over4=sum(h[16:]),clipped=h[255])
    return result


def verify(root, scenes=TICKS):
    summaries, series, maps, memory, reference = [], [], [], {}, {}
    for scene in scenes:
        expected = {}
        items = json.loads((root/f"files-{scene}.json").read_text())
        for mode in modes(scene):
            tag = f"{scene}-{mode}"
            def same(key,value):
                require(expected.setdefault(key,value)==value,(tag,key))
            def digest(name):
                return items[tag+"/"+name]["sha256"]
            for key,item in items.items():
                if key.startswith(tag+"/") or key==tag+".csv":
                    if (root/key).is_file():
                        transfer["check"](root/key,item)
            require(digest("input.scene")==transfer["digest"](root/(scene+".scene")),tag)
            for key in TRACES:
                same(key,digest(key))
            if scene=="rise":
                reference[mode]=[digest(k) for k in (*TRACES,"0020.png")]
            if scene=="clip":
                require(reference[mode]==[digest(k) for k in (*TRACES,"0020.png")],tag)
            device = (root/tag/"device.txt").read_text().strip()
            require(device.startswith("3840x2160 / MSAA 2 / mirror 4 / NVIDIA GeForce RTX 4070 Ti SUPER / Direct3D 12"),device)
            conf = (root/tag/"render.txt").read_text()
            flag = "" if mode=="BASE" else " REFRACT_"+mode
            crop = " CLIP_RISE" if scene=="clip" else ""
            flags = f"diagnostics=GPU_STAGES{flag} MIRROR_1080 MSAA_2{crop}\n"
            require(flags in conf,conf)
            same("settings",re.sub(r"(refraction|fullscreen)_dxil=.*\n","",conf.replace(flags,"")))
            if mode!="BASE":
                for key in ("refraction_dxil","fullscreen_dxil"):
                    same(key,re.search(key+r"=(\w+)",conf)[1])
            frames = table(root/tag/"frames.csv")
            same("cache",[r["road_reused"] for r in frames])
            with (root/(tag+".csv")).open() as f:
                log = list(csv.reader(f))
            def records(name):
                return [r[1:] for r in log if r and r[0]==name]
            rays = records("ray")
            header,*times = records("passes")
            require(len(frames)==len(times)==FRAMES[scene] and
                    len(rays)==(0 if mode=="BASE" else len(frames)),tag)
            if mode!="BASE":
                tier,sm,refit=map(int,records("dxr")[0])
                require(tier>=11 and sm>=101 and refit==1,tag)
                same("geometry",records("tree"))
                alloc = {name:int(size) for name,_,size in records("memory")}
                require({"animals","fixed","refraction","shift","scratch"}<=alloc.keys(),tag)
                require(memory.setdefault("alloc",alloc)==alloc,tag)
            mapped = mode in ("FLAT","1")
            observations = [shifts(scene,mode,r) for r in records("shift")]
            require([r["tick"] for r in observations]==(TICKS[scene] if mapped else []),tag)
            if scene=="clip":
                continue
            maps.extend(observations)
            for tick in TICKS[scene]:
                for suffix in (("",".object.png") if mapped else ("",)):
                    path = root/tag/f"{tick:04}.png{suffix}"
                    with path.open("rb") as f:
                        require(f.read(24)[16:24]==struct.pack(">II",3840,2160),path)
            timed = []
            for i,frame in enumerate(frames):
                require(int(frame["tick"])==i and int(frame["warmup"])==int(i<24),tag)
                total = float(frame["gpu_ms"])
                parts = dict(zip(header,map(float,times[i]),strict=True))
                require(all(v>=0 and math.isfinite(v) for v in parts.values()) and
                        abs(sum(parts.values())-total)<.00002,(tag,i))
                stages = [0.]*7
                if rays:
                    stages = list(map(float,rays[i][1:]))
                    require(int(rays[i][0])==i and len(stages)==7 and min(stages)>=0 and
                            stages[-1]>0 and sum(stages)<=parts["resolve"]+.00002,(tag,i))
                if i<24 or any(0<=i-t<3 for t in TICKS[scene]):
                    continue
                timed.append(dict(scene=scene,mode=mode,tick=i,total=total,mirror=parts["mirror"],
                                  update=round(sum(stages[:-1]),6),trace=stages[-1],
                                  dxr=round(sum(stages),6),film=parts["film"]))
            series.extend(timed)
            item = dict(scene=scene,mode=mode,frames=len(timed))
            for key in ("total","trace","update","dxr","mirror","film"):
                item[key],item[key+"_p95"]=stats([r[key] for r in timed])
            summaries.append(item)
    if "rise" in scenes:
        selection = table(root/"rise-BASE/selection.csv")
        require(len(selection)==FRAMES["rise"] and all(row["subject"]=="swimmer-3" for row in selection),
                "wrong swimmer")
        heights = [dict(tick=int(r["tick"]),cm=round(-100*float(r["y"]),3))
                   for r in table(root/"rise-BASE/animals.csv") if r["subject"]=="swimmer-3"]
        require(len(heights)==FRAMES["rise"] and heights[20]["cm"]-heights[231]["cm"]>8,heights[::60])
        write_csv(root/"depth.csv",heights)
    for scene in ("back","lip"):
        if scene in scenes:
            contact = table(root/f"{scene}-BASE/contact.csv")
            require(not contact[44]["tap_time"] and contact[45]["tap_time"],scene)
    write_csv(root/"summary.csv",summaries)
    write_csv(root/"series.csv",series)
    (root/"metrics.json").write_text(json.dumps(dict(observations=maps,memory=memory),indent=2))


def checks(root):
    # Compare the same areas of the final images, before video encoding.
    rows=[]
    for t,x,y in [(20,959,1110),(145,1376,1010),(231,959,850)]:
        raw={m:ffmpeg("-i",root/f"rise-{m}/{t:04}.png","-vf",f"crop=512:288:{x}:{y}",
                      "-pix_fmt","rgb24","-f","rawvideo","-") for m in MODES}
        for m in ("BASE","FLAT","4"):
            delta=bytes(abs(a-b) for a,b in zip(raw[m],raw["1"],strict=True))
            require(len(delta)==512*288*3,t)
            changed=sum(max(delta[j:j+3])>=8 for j in range(0,len(delta),3))
            rows.append(dict(tick=t,x=x,y=y,mode=m,reference="1",mean=round(sum(delta)/len(delta),3),
                             percent=round(100*changed/(512*288),3)))
    write_csv(root/"areas.csv",rows)
    # Distance to a non-water pixel, in the square neighbourhood of a miss.
    masks = ffmpeg("-i",root/"lip-1/0076.png.object.png","-pix_fmt","rgb24","-f","rawvideo","-")
    pink = bytes.fromhex("e642a0")
    dry = bytes.fromhex("080d15")
    misses=[]
    i=0
    while (i:=masks.find(pink,i))>=0:
        if i%3==0:
            misses.append(i//3)
        i+=3
    def close(p,r):
        y,x=divmod(p,3840)
        for j in range(max(0,y-r),min(2160,y+r+1)):
            start=j*3840+max(0,x-r)
            end=j*3840+min(3840,x+r+1)
            if dry in masks[start*3:end*3]:
                return True
        return False
    meta=json.loads((root/"metrics.json").read_text())
    hit=next(o for o in meta["observations"] if o["scene"]=="lip" and o["mode"]=="1" and o["tick"]==76)
    require(hit["misses"]==len(misses),"map class mismatch")
    write_csv(root/"shoreline.csv",[dict(radius=r,covered=sum(close(p,r) for p in misses),
                                        total=len(misses)) for r in (1,3,8)])


def movie(root):
    args = []
    for mode in modes("clip"):
        clip = root/f"clip-{mode}/wire.bgra"
        size = 1024*576*4
        require(clip.stat().st_size==FRAMES["clip"]*size,clip)
        with clip.open("rb") as frames:
            for tick in TICKS["rise"]:
                frames.seek(size*tick)
                data = frames.read(size)
                ref = root/f"rise-{mode}/{tick:04}.png"
                require(ffmpeg("-i",ref,"-vf","crop=1024:576:928:792","-pix_fmt","bgra",
                               "-f","rawvideo","-")==data,(clip,tick))
        args.extend(["-f","rawvideo","-pixel_format","bgra","-video_size","1024x576",
                     "-framerate","60","-i",clip])
    ffmpeg(*args,"-filter_complex","[0:v][1:v]vstack=2,format=yuv420p","-c:v","libx264",
           "-preset","fast","-crf","11","-movflags","+faststart",root/"rise.mp4")


def page(root):
    data = json.loads((root/"metrics.json").read_text())
    data.update(summary=table(root/"summary.csv"),depth=table(root/"depth.csv"))
    html = Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(html.replace("__DATA__",json.dumps(data,allow_nan=False)))


def publish(root,name):
    hero = [root/"rise-1/0231.png",root/"rise-1/0231.png.object.png"]
    files = [root/"revision.txt",root/"compiler.txt",root/"rise.mp4"]
    for pattern in ("*.json","*.scene","*-*/render.txt","*-*/*.png","*-*/*.csv","*-*/device.txt","*.csv"):
        files.extend(sorted(root.glob(pattern)))
    subprocess.run(["tools/gallery.sh","add","refraction-"+name,*hero,
                    "--title","11　水面までの距離","--labels","浅瀬へ","位置のずれ",
                    "--note","砂底の上を泳ぐ3匹目の浮上を追う。光線を水中で曲げたとき、ヒレと砂粒はどれだけ違う場所に見えるか。",
                    "--settings","DXR 1.1  ／  4K  ／  空気から水へ",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/refraction-report.py {name} restore",
                    "--attach",*(f for f in files if f not in hero)],check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args = parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root = Path("target/windows-link/Refraction-"+args.name)
    if args.action=="restore":
        restore_files(root,root,["refraction-"+args.name])
        verify(root)
        return page(root)
    if args.action=="publish":
        return publish(root,args.name)
    if args.action=="fetch":
        for scene in TICKS:
            fetch(root,scene)
    verify(root)
    if args.action=="report":
        checks(root)
        movie(root)
        page(root)


if __name__=="__main__":
    main()
