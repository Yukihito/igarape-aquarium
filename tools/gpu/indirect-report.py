"""Reproduce the local one-bounce and moving occlusion comparison."""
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

MODES = ("BASE","CTRL","COLOR","BLOCK","GREY","4","16")
CROPS = dict(litter=("LITTER",1304,586), chip=("LEGS",2056,1056), lift=("FIN",1536,1232))
MOVIE = ("BASE","4","16")
TICKS = (20,90,165)
FRAMES = 180
SHADERS = ("receiver","indirect","live","creature","shell","surface")


def groups(scene):
    for i in range(0,len(MODES),3):
        yield scene+str(i//3), MODES[i:i+3]


def fetch(root, scene):
    for part, keys in groups(scene):
        names, get = [], []
        for mode in keys:
            tag = f"{scene}-{mode}"
            get.append(tag+".csv")
            get.extend(tag+"/"+f for f in ("render.txt","frames.csv","device.txt"))
            for f in (*TRACES,"input.scene"):
                keep = mode=="BASE" and f in ("animals.csv","selection.csv")
                (get if keep else names).append(tag+"/"+f)
            for tick in TICKS:
                get.append(f"{tag}/{tick:04}.png")
            (get if mode in MOVIE else names).append(tag+"/wire.bgra")
        retrieve(root,"experiments/"+root.name+"/",part,get+names,get)


def table(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def frame(root, scene, mode, tick):
    return root/f"{scene}-{mode}"/f"{tick:04}.png"



def verify(root, scenes=CROPS):
    summaries, series, memory = [], [], {}
    for scene in scenes:
        expected = {}
        def same(key,value):
            require(expected.setdefault(key,value)==value,(scene,key))
        for part, keys in groups(scene):
            items = json.loads((root/f"files-{part}.json").read_text())
            for key,item in items.items():
                require(item["windows"].endswith("/"+key),key)
                if (root/key).is_file():
                    transfer["check"](root/key,item)
            for mode in keys:
                tag = f"{scene}-{mode}"
                folder = root/tag
                def digest(name):
                    return items[tag+"/"+name]["sha256"]
                require(digest("input.scene")==transfer["digest"](root/(scene+".scene")),tag)
                for key in TRACES:
                    same(key,digest(key))
                for tick in TICKS:
                    path = frame(root,scene,mode,tick)
                    with path.open("rb") as f:
                        require(f.read(24)[16:24]==struct.pack(">II",3840,2160),path)
                device = (folder/"device.txt").read_text().strip()
                require(device.startswith("3840x2160 / MSAA 2 / mirror 4 / NVIDIA GeForce RTX 4070 Ti SUPER / Direct3D 12"),device)
                same("device",device)
                conf = (folder/"render.txt").read_text()
                dxr = mode!="BASE"
                flag = " GI_"+mode if dxr else ""
                flags = f"diagnostics=GPU_STAGES{flag} MIRROR_1080 MSAA_2 CLIP_{CROPS[scene][0]}\n"
                require(flags in conf,conf)
                same("settings",re.sub(r"gi_\w+_dxil=.*\n","",conf.replace(flags,"")))
                if dxr:
                    for key in SHADERS:
                        same(key,re.search("gi_"+key+r"_dxil=(\w+)",conf)[1])
                frames = table(folder/"frames.csv")
                same("cache",[r["road_reused"] for r in frames])
                with (root/(tag+".csv")).open() as f:
                    log = list(csv.reader(f))
                def records(name):
                    return [r[1:] for r in log if r and r[0]==name]
                rays = records("ray")
                header,*times = records("passes")
                require(len(frames)==len(times)==FRAMES and len(rays)==(FRAMES if dxr else 0),tag)
                sun = 2048
                w,h,size,atlas,tile,film = map(int,records("lighting")[0])
                require((w,h,atlas,tile)==(sun,sun,1152,384),tag)
                if dxr:
                    tier,sm,refit = map(int,records("dxr")[0])
                    require(tier>=11 and sm>=101 and refit==1,tag)
                    same("geometry",records("tree"))
                    alloc = {name:int(size) for name,_,size in records("memory")}
                    require({"animals","fixed","plants","cards","scratch"}<=alloc.keys(),tag)
                    require(memory.setdefault("alloc",alloc)==alloc,tag)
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
                                stages[-1]>0 and sum(stages)<=parts["pavement"]+parts["detail"]+.00002,(tag,i))
                    if i>=24 and not any(0<=i-t<=2 for t in TICKS):
                        timed.append(dict(scene=scene,mode=mode,tick=i,total=total,shadow=parts["shadow"],
                                          update=round(sum(stages[:-1]),6),detail=parts["detail"],
                                          draw=round(parts["pavement"]-sum(stages[:-1]),6)))
                series.extend(timed)
                item = dict(scene=scene,mode=mode,frames=len(timed))
                for key in ("total","shadow","update","detail","draw"):
                    item[key],item[key+"_p95"]=stats([r[key] for r in timed])
                summaries.append(item)
    if set(scenes)==set(CROPS):
        write_csv(root/"summary.csv",summaries)
        write_csv(root/"series.csv",series)
        (root/"memory.json").write_text(json.dumps(memory,indent=2))
    return summaries

# Images are compared after lens effects, but before movie encoding.
# The grey intervention changes ONLY the chroma of local stones and litter.
PAIRS = dict(total=("BASE","16"), control=("BASE","CTRL"), back=("CTRL","COLOR"),
             shade=("CTRL","BLOCK"), pigment=("GREY","16"), budget=("4","16"))


def patch(data, x, y, w, h):
    return b"".join(data[i:i+3*w] for i in range((3840*y+x)*3,(3840*(y+h)+x)*3,3840*3))


def areas(root, scene):
    _,x,y = CROPS[scene]
    rows = []
    for tick in TICKS:
        images = {m:ffmpeg("-i",frame(root,scene,m,tick),"-pix_fmt","rgb24","-f","rawvideo","-")
                  for m in MODES}
        for term,(a,b) in PAIRS.items():
            # SIMD absolute difference, preserving full RGB (no conversion to YUV).
            diff = ffmpeg("-i",frame(root,scene,a,tick),"-i",frame(root,scene,b,tick),
                          "-filter_complex","[0]format=gbrp[a];[1]format=gbrp[b];[a][b]blend=all_mode=difference",
                          "-pix_fmt","rgb24","-f","rawvideo","-")
            require(len(diff)==3840*2160*3,term)
            box = patch(diff,x,y,512,288)
            # Find the highest mean absolute difference on an aligned grid
            # of 80 px squares. This gives the reader a place to start.
            peak,px,py = max((sum(patch(diff,u,v,80,80)),u,v)
                             for v in range(0,2160,80) for u in range(0,3840,80))
            before,after = (patch(images[m],px,py,80,80) for m in (a,b))
            color = [round((sum(after[j::3])-sum(before[j::3]))/6400,5) for j in range(3)]
            require(sum(abs(i-j) for i,j in zip(before,after))==peak,(term,tick))
            rows.append(dict(scene=scene,tick=tick,term=term,full=round(sum(diff)/len(diff),7),
                             crop=round(sum(box)/len(box),6),peak=round(peak/19200,5),
                             x=px+40,y=py+40,r=color[0],g=color[1],b=color[2]))
    write_csv(root/(scene+"-areas.csv"),rows)


def movie(root, scene):
    _,x,y = CROPS[scene]
    args, gray = [], {}
    size = 512*288
    for mode in MOVIE:
        clip = root/f"{scene}-{mode}/wire.bgra"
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
    layout = ("[0]format=gbrp,split[a][aa];[1]format=gbrp[b];[2]format=gbrp,split=3[c][cc][ccc];"
              "[a][c]hstack[top];[aa][cc]blend=all_mode=difference,lutrgb=r=val*12:g=val*12:b=val*12[p];"
              "[b][ccc]blend=all_mode=difference,lutrgb=r=val*12:g=val*12:b=val*12[q];"
              "[p][q]hstack[bottom];[top][bottom]vstack,format=yuv420p")
    ffmpeg(*args,"-filter_complex",layout,"-c:v","libx264",
           "-preset","fast","-crf","11","-movflags","+faststart",root/(scene+".mp4"))
    rows = [dict(tick=t) for t in range(FRAMES)]
    for mode in MOVIE[:-1]:
        prev = None
        for i,row in enumerate(rows):
            sl = slice(i*size,(i+1)*size)
            delta = [a-b for a,b in zip(gray[mode][sl],gray["16"][sl],strict=True)]
            row["error_"+mode] = round(sum(map(abs,delta))/size,6)
            row["change_"+mode] = (round(sum(abs(a-b) for a,b in zip(delta,prev))/size,6)
                                    if prev is not None else "")
            prev = delta
    write_csv(root/(scene+"-motion.csv"),rows)



def maps(root, scene):
    # Channel sums in aligned squares. Subtract before quantizing to retain
    # colour differences smaller than a single display level.
    grids = []
    for tick in TICKS:
        for mode in MODES:
            rgb = ffmpeg("-i",frame(root,scene,mode,tick),"-pix_fmt","rgb24","-f","rawvideo","-")
            blocks = []
            for y in range(0,2160,80):
                for x in range(0,3840,80):
                    tile = patch(rgb,x,y,80,80)
                    blocks.append([sum(tile[j::3]) for j in range(3)])
            grids.append(dict(t=tick,m=mode,values=blocks))
    (root/(scene+"-grid.json")).write_text(json.dumps(grids,separators=(",",":")))


def page(root):
    data = dict(grids={s:json.loads((root/(s+"-grid.json")).read_text()) for s in CROPS},
                summary=table(root/"summary.csv"),
                motion={s:table(root/(s+"-motion.csv")) for s in CROPS},
                areas=sum((table(root/(s+"-areas.csv")) for s in CROPS),[]),
                memory=json.loads((root/"memory.json").read_text())["alloc"])
    html = Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(html.replace("__DATA__",json.dumps(data,allow_nan=False)))



def publish(root,name):
    hero = [frame(root,"litter",mode,20) for mode in ("BASE","16")]
    files = [root/"revision.txt",root/"compiler.txt",*(root/(s+".mp4") for s in CROPS)]
    for pattern in ("*.json","*.scene","*-*/render.txt","*-*/*.png","*-*/*.csv","*-*/device.txt","*.csv"):
        files.extend(sorted(root.glob(pattern)))
    subprocess.run(["tools/gallery.sh","add","indirect-"+name,*hero,
                    "--title","13　近くから返る光","--labels","現行","動的な間接光",
                    "--note","落ち葉の上を通るヒレ、小石をまたぐ三葉虫、砂底からの泳ぎ出し。体に届く光と生物が遮る光を別々に見る。",
                    "--settings","DXR 1.1  ／  4K  ／  近傍16 cm",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/indirect-report.py {name} restore",
                    "--attach",*(f for f in files if f not in hero)],check=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args = parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root = Path("target/windows-link/Indirect-"+args.name)
    if args.action=="restore":
        restore_files(root,root,["indirect-"+args.name])
        verify(root)
        return page(root)
    if args.action=="publish":
        return publish(root,args.name)
    if args.action=="fetch":
        for scene in CROPS:
            fetch(root,scene)
    verify(root)
    if args.action=="report":
        for scene in CROPS:
            areas(root,scene)
            movie(root,scene)
            maps(root,scene)
        page(root)


if __name__=="__main__":
    main()
