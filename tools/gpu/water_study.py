"""Matched 4K water observations. Share trace checks, time windows and image statistics."""
import csv
import json
import math
import struct
from observation import TRACES, ffmpeg, require, retrieve, stats, transfer, write_csv

TICKS = (20,90,165)
FRAMES = 180

def table(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def frame(root, scene, mode, tick):
    return root/f"{scene}-{mode}"/f"{tick:04}.png"


class WaterStudy:
    def __init__(self, prefix, modes, crops, movie, pairs, passes, event, mounts=None):
        self.mounts = mounts or {}
        self.prefix, self.modes, self.crops = prefix, modes, crops
        # The event movie isolates a fourth input, such as the fine sediment.
        self.clip_modes, self.pairs, self.passes, self.event = movie, pairs, passes, event

    def groups(self, scene):
        for i in range(0,len(self.modes),3):
            yield scene+str(i//3), self.modes[i:i+3]

    def fetch(self, root, scene):
        for part, keys in self.groups(scene):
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
                (get if mode in self.clip_modes else names).append(tag+"/wire.bgra")
            retrieve(root,"experiments/"+root.name+"/",part,get+names,get)

    def verify(self, root, scenes=None):
        if scenes is None:
            scenes=self.crops
        summaries, series = [], []
        for scene in scenes:
            mounted = scene in self.mounts
            expected = {}
            def same(key,value):
                require(expected.setdefault(key,value)==value,(scene,key))
            for part, keys in self.groups(scene):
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
                    layout = "MSAA 4 / mirror 0" if mounted else "MSAA 2 / mirror 4"
                    require(device.startswith(f"3840x2160 / {layout} / NVIDIA GeForce RTX 4070 Ti SUPER / Direct3D 12"),device)
                    same("device",device)
                    conf = (folder/"render.txt").read_text()
                    # The original experiment used the old material by default.
                    # Since adoption, request it explicitly for the control.
                    explicit = self.prefix in ("TISSUE","CAUST","FOG") and " "+self.prefix+"_BASE" in conf
                    flag = " "+self.prefix+"_"+mode if mode!="BASE" or explicit else ""
                    flags = f"diagnostics=GPU_STAGES{flag} MIRROR_1080 MSAA_2 CLIP_{self.crops[scene][0]}\n"
                    if mounted:
                        flags = f"diagnostics=MOUNT_4K{flag}\n"
                        require("app=specimen\n" in conf and f"flags={self.mounts[scene]}\n" in conf,conf)
                    require(flags in conf,conf)
                    same("settings",conf.replace(flags,""))
                    frames = table(folder/"frames.csv")
                    same("cache",[r["road_reused"] for r in frames])
                    with (root/(tag+".csv")).open() as f:
                        log = list(csv.reader(f))
                    def records(name):
                        return [r[1:] for r in log if r and r[0]==name]
                    require(len(frames)==FRAMES and not records("ray"),tag)
                    passes = records("passes")
                    if mounted:
                        # The viewer records the full GPU frame only.
                        require(not passes,tag)
                    else:
                        header,*times = passes
                        require(len(times)==FRAMES,tag)
                        w,h,size,atlas,tile,film = map(int,records("lighting")[0])
                        require((w,h,atlas,tile)==(2048,2048,1152,384),tag)
                        same("allocations",[records(k) for k in ("scene","mirror","raster","lighting")])
                    timed = []
                    for i,row in enumerate(frames):
                        require(int(row["tick"])==i and int(row["warmup"])==int(i<24),tag)
                        total = float(row["gpu_ms"])
                        require(math.isfinite(total) and total>0,(tag,i))
                        phases = dict.fromkeys(self.passes,"")
                        if not mounted:
                            parts = dict(zip(header,map(float,times[i]),strict=True))
                            require(all(v>=0 and math.isfinite(v) for v in parts.values()) and
                                    abs(sum(parts.values())-total)<.00002,(tag,i))
                            phases = {k:parts[v] for k,v in self.passes.items()}
                        if i>=24 and not any(0<=i-t<=2 for t in TICKS):
                            timed.append(dict(scene=scene,mode=mode,tick=i,total=total,**phases))
                    require(len(timed)==150,tag)
                    series.extend(timed)
                    item = dict(scene=scene,mode=mode,frames=len(timed))
                    for key in ("total",*self.passes):
                        values = [r[key] for r in timed if r[key]!=""]
                        item[key],item[key+"_p95"]=stats(values) if values else ("","")
                    summaries.append(item)
        if set(scenes)==set(self.crops):
            write_csv(root/"summary.csv",summaries)
            write_csv(root/"series.csv",series)
        return summaries

    def areas(self, root, scene):
        _,x,y = self.crops[scene]
        rows = []
        for tick in TICKS:
            images = {m:ffmpeg("-i",frame(root,scene,m,tick),"-pix_fmt","rgb24","-f","rawvideo","-")
                      for m in self.modes}
            for term,(a,b) in self.pairs.items():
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

    def movie(self, root, scene):
        _,x,y = self.crops[scene]
        args, gray = [], {}
        size = 512*288
        for mode in self.clip_modes:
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
        layout = ("[0]format=gbrp[a];[1]format=gbrp[b];[2]format=gbrp,split=3[c][cc][ccc];"
                  "[a][c]hstack[top];[3]format=gbrp[d];[d][cc]blend=all_mode=difference,lutrgb=r=val*12:g=val*12:b=val*12[p];"
                  "[b][ccc]blend=all_mode=difference,lutrgb=r=val*12:g=val*12:b=val*12[q];"
                  "[p][q]hstack[bottom];[top][bottom]vstack,format=yuv420p")
        if scene!=self.event:
            # Outside the event scene compare against the stock renderer.
            layout = layout.replace("[0]format=gbrp[a]", "[0]format=gbrp,split[a][d]").replace(
                "[3]format=gbrp[d];", "")
        ffmpeg(*args,"-filter_complex",layout,"-c:v","libx264",
               "-preset","fast","-crf","11","-movflags","+faststart",root/(scene+".mp4"))
        rows = [dict(tick=t) for t in range(FRAMES)]
        for mode in (self.clip_modes[0],self.clip_modes[1],self.clip_modes[3]):
            prev = None
            for i,row in enumerate(rows):
                sl = slice(i*size,(i+1)*size)
                delta = [a-b for a,b in zip(gray[mode][sl],gray[self.clip_modes[2]][sl],strict=True)]
                row["error_"+mode] = round(sum(map(abs,delta))/size,6)
                row["change_"+mode] = (round(sum(abs(a-b) for a,b in zip(delta,prev))/size,6)
                                        if prev is not None else "")
                prev = delta
        write_csv(root/(scene+"-motion.csv"),rows)


    def maps(self, root, scene):
        # Channel sums in aligned squares. Subtract before quantizing to retain
        # colour differences smaller than a single display level.
        grids = []
        for tick in TICKS:
            for mode in self.modes:
                rgb = ffmpeg("-i",frame(root,scene,mode,tick),"-pix_fmt","rgb24","-f","rawvideo","-")
                blocks = []
                for y in range(0,2160,80):
                    for x in range(0,3840,80):
                        tile = patch(rgb,x,y,80,80)
                        blocks.append([sum(tile[j::3]) for j in range(3)])
                grids.append(dict(t=tick,m=mode,values=blocks))
        (root/(scene+"-grid.json")).write_text(json.dumps(grids,separators=(",",":")))


def patch(data, x, y, w, h):
    return b"".join(data[i:i+3*w] for i in range((3840*y+x)*3,(3840*(y+h)+x)*3,3840*3))
