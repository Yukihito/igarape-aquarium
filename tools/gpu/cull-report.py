"""Compare CPU spans, indirect draws, and a single-frustum negative control."""
import argparse
import csv
import json
import math
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import TRACES, ffmpeg, require, restore_files, retrieve, stats, transfer, write_csv

TICKS = dict(canopy=[20,90,165], water=[20,90,165], walk=[80,331,421,444,508,635,697,751])
CLIPS = dict(canopy=(1392,216,512,288), water=(2496,480,512,224))
FLAGS = dict(cpu="", gpu=" GPU_CULL", audit=" GPU_CULL CHECK_CULL", world=" WORLD_ONLY")
ROUNDS = ("sample","1","2","3","4")


def modes(trial):
    return ("audit","cpu","world") if trial == "sample" else ("cpu","gpu")


def fetch(root, scene, trial):
    tag = scene+"-"+trial
    names, get = [], []
    for mode in modes(trial):
        folder = tag+"-"+mode
        files = ["device.txt","render.txt","frames.csv"]
        names.extend(folder+"/"+n for n in (*TRACES,"input.scene"))
        if trial == "sample":
            visual = [f"{t:04}.png" for t in TICKS[scene]]
            if scene in CLIPS:
                visual.append("wire.bgra")
            if mode == "cpu":
                # Duplicate images and raw clips stay on the GPU PC. Require
                # exact equality to the images used in the report below.
                names.extend(folder+"/"+n for n in visual)
            else:
                files.extend(visual)
        else:
            names.append(folder+"/0020.png")
        get.append(folder+".csv")
        get.extend(folder+"/"+n for n in files)
    retrieve(root,"experiments/"+root.name+"/",tag,names+get,get)


def table(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def read_run(root, scene, trial, mode, *, flags=None):
    tag = f"{scene}-{trial}-{mode}"
    folder = root/tag
    size = "3840x2160 / MSAA 2 / mirror 4"
    device = (folder/"device.txt").read_text().strip()
    require(device.startswith(size+" / NVIDIA GeForce RTX 4070 Ti SUPER / Direct3D 12"), device)
    opts = (FLAGS[mode] if flags is None else flags)+" MIRROR_1080"
    audit = "CHECK_CULL" in opts.split()
    gpu = "GPU_CULL" in opts.split()
    if trial == "sample" and scene == "water":
        opts += " MIRROR_CLIP"
    opts += " MSAA_2"
    if trial == "sample" and scene == "canopy":
        opts += " CLIP_CANOPY"
    settings = (folder/"render.txt").read_text()
    diagnostics = f"diagnostics=GPU_STAGES{opts}\n"
    require(diagnostics in settings and "target="+size in settings, settings)
    with (root/(tag+".csv")).open() as f:
        lines = list(csv.reader(f))
    def log(key):
        return [r[1:] for r in lines if r and r[0] == key]
    require(log("mirror")[0][:4] == ["1920","1080","4","4"], tag)
    frames = table(folder/"frames.csv")
    header,*passes = log("passes")
    extra, checked, allocation = log("indirect"),log("checked"),log("selection")
    count = 780 if scene == "walk" else 180
    require(len(frames)==len(passes)==count, tag)
    require(len(checked)==(12*count if audit else 0),tag)
    require(len(extra)==(count if gpu else 0) and len(allocation)==int(gpu),tag)
    timings, checks = [], []
    for t, frame in enumerate(frames):
        require(int(frame["tick"])==t and int(frame["warmup"])==int(t<24),tag)
        groups = dict(zip(header,map(float,passes[t]),strict=True))
        cpu_ms, gpu_ms = float(frame["cpu_ms"]),float(frame["gpu_ms"])
        require(all(math.isfinite(v) and v>=0 for v in groups.values()) and cpu_ms>0 and
                abs(sum(groups.values())-gpu_ms)<.00001, (tag,t))
        indirect = float(extra[t][0]) if gpu else 0
        require(0<=indirect<=groups["prepare"],tag)
        if audit:
            for i,line in enumerate(checked[12*t:12*t+12]):
                tick,slot,total,draws,tris,off = map(int,line)
                require((tick,slot)==(t,i) and 0<=off<=tris<=total and 0<=draws<=tris, (tag,line))
                checks.append(dict(scene=scene,tick=t,slot=i,total=total,draws=draws,triangles=tris,
                                   outside=off))
        if trial!="sample" and t>=24:
            timings.append(dict(scene=scene,trial=trial,mode=mode,tick=t,cpu_ms=cpu_ms,gpu_ms=gpu_ms,
                                selection_ms=indirect,**groups))
    return (checks,timings,allocation,[r["road_reused"] for r in frames],
            re.sub("input=.*\n","",settings.replace(diagnostics,"")))


def verify(root, scenes=TICKS, rounds=ROUNDS):
    runs, checks, expected = [], [], {}
    for scene in scenes:
        for trial in rounds:
            label = scene+"-"+trial
            files = json.loads((root/f"files-{label}.json").read_text())
            tape = root/(scene+(".scene" if trial=="sample" else "-time.scene"))
            for mode in modes(trial):
                tag = label+"-"+mode
                def match(key,val):
                    require(expected.setdefault(key,val)==val,(tag,key))
                def sha(name):
                    return files[tag+"/"+name]["sha256"]
                require(sha("input.scene")==transfer["digest"](tape),tag)
                for name in TRACES:
                    match((scene,name),sha(name))
                if trial!="sample" or mode!="world":
                    for t in TICKS[scene] if trial=="sample" else [20]:
                        match((scene,t),sha(f"{t:04}.png"))
                    if trial=="sample" and scene in CLIPS:
                        match((scene,"raw"),sha("wire.bgra"))
                audit,rows,allocation,road,config = read_run(root,scene,trial,mode)
                if allocation:
                    match("buffer",allocation[0])
                match((scene,"reuse"),road)
                match("config",config)
                checks.extend(audit)
                runs.extend(rows)
    print("Matched traces, frames, commands:",len(checks),"intervals,",len(runs),"timed frames")
    if rounds!=ROUNDS:
        return
    write_csv(root/"samples.csv",runs)
    write_csv(root/"selection.csv",checks)
    summary=[]
    for scene in scenes:
        for mode in ("cpu","gpu"):
            for trial in (*ROUNDS[1:],"all"):
                group=[r for r in runs if r["mode"]==mode and r["scene"]==scene
                       and (trial=="all" or r["trial"]==trial)]
                row=dict(scene=scene,mode=mode,trial=trial,frames=len(group),
                         allocated=int(expected["buffer"][-1]) if mode=="gpu" else 0)
                for k in ("cpu_ms","gpu_ms","selection_ms","prepare","shadow","mirror","street","detail","pavement"):
                    row[k+"_p50"],row[k+"_p95"]=stats([r[k] for r in group])
                row["over60"]=sum(r["gpu_ms"]>1000/60 for r in group)
                summary.append(row)
    write_csv(root/"summary.csv",summary)


def media(root,scene):
    # All three raw frames at the marks must be exact crops of final 4K PNGs.
    if scene in CLIPS:
        x,y,w,h=CLIPS[scene]
        inputs=[]
        for mode in ("audit","world"):
            src=root/f"{scene}-sample-{mode}"
            clip=src/"wire.bgra"
            require(clip.stat().st_size==w*h*4*180,clip)
            with clip.open("rb") as f:
                for t in TICKS[scene]:
                    f.seek(w*h*4*t)
                    pixels=ffmpeg("-i",src/f"{t:04}.png","-vf",f"crop={w}:{h}:{x}:{y}",
                                  "-pix_fmt","bgra","-f","rawvideo","-")
                    require(f.read(w*h*4)==pixels,(scene,t))
            inputs.extend(["-f","rawvideo","-pixel_format","bgra","-video_size",f"{w}x{h}",
                           "-framerate","60","-i",clip])
        ffmpeg(*inputs,"-filter_complex",
               "[0:v]format=gbrp,split[a][aa];[1:v]format=gbrp,split[b][bb];"
               "[aa][bb]blend=all_mode=difference,lutrgb=r=val*4:g=val*4:b=val*4[d];"
               f"[a][b][d]hstack=3,scale=3072:{h*2}:flags=neighbor,format=yuv420p",
               "-c:v","libx264","-crf","10","-preset","fast","-movflags","+faststart",root/f"{scene}.mp4")
    rows=[]
    for t in TICKS[scene]:
        args=[arg for mode in ("audit","world") for arg in ("-i",root/f"{scene}-sample-{mode}/{t:04}.png")]
        diff=ffmpeg(*args,"-filter_complex","[0:v]format=gbrp[a];[1:v]format=gbrp[b];"
                    "[a][b]blend=all_mode=difference","-pix_fmt","rgb24","-f","rawvideo","-")
        require(len(diff)==3840*2160*3,scene)
        # Threshold any RGB channel, not the number of changed bytes.
        mask=diff.translate(bytes([0]*8+[1]*248))
        bits=0
        for c in range(3):
            bits |= int.from_bytes(mask[c::3],"little")
        rows.append(dict(scene=scene,tick=t,mae=round(sum(diff)/len(diff),4),
                         pct8=round(100*bits.bit_count()/(3840*2160),4)))
        if t==(421 if scene=="walk" else 90):
            ffmpeg(*args,"-filter_complex","[0:v]format=gbrp,split[a][aa];[1:v]format=gbrp,split[b][bb];"
                   "[aa][bb]blend=all_mode=difference,lutrgb=r=val*4:g=val*4:b=val*4[d];"
                   "[a][b][d]hstack=3,scale=2160:405:flags=lanczos",
                   "-frames:v","1",root/f"{scene}.png")
    write_csv(root/f"{scene}-control.csv",rows)


def clock(root, remote=None):
    # Separate ABBA experiment, since per-draw clock calls perturb encoding.
    results=[]
    for trial in ("1","2"):
        name="walk-"+trial
        baseline=json.loads((root/f"files-{name}.json").read_text())
        if remote:
            fetch(remote,"walk",trial)
            (root/f"clock-{trial}.json").write_bytes((remote/f"files-{name}.json").read_bytes())
        evidence=json.loads((root/f"clock-{trial}.json").read_text())
        for mode in ("cpu","gpu"):
            tag=name+"-"+mode
            for path in (*TRACES,"input.scene","0020.png","device.txt"):
                key=tag+"/"+path
                require(baseline[key]["sha256"]==evidence[key]["sha256"],key)
            if not remote:
                continue
            a=(root/tag/"render.txt").read_text()
            b=(remote/tag/"render.txt").read_text()
            require(a.replace(" MIRROR_1080"," CULL_CLOCK MIRROR_1080")==b,tag)
            with (remote/(tag+".csv")).open() as f:
                values=[float(r[1]) for r in csv.reader(f) if r and r[0]=="record_us"]
            frames=table(remote/tag/"frames.csv")
            require(len(frames)==len(values)==780,tag)
            for i,v in enumerate(values):
                require(0<v<=float(frames[i]["cpu_ms"])*1000,tag)
                if i>=24:
                    results.append(dict(mode=mode,trial=trial,tick=i,record_us=v))
    if remote:
        (root/"clock-revision.txt").write_bytes((remote/"revision.txt").read_bytes())
        write_csv(root/"clock.csv",results)


def page(root):
    timings=table(root/"summary.csv")
    checked=table(root/"selection.csv")
    clocked=table(root/"clock.csv")
    spans={}
    for mode in ("cpu","gpu"):
        spans[mode]=stats([float(r["record_us"]) for r in clocked if r["mode"]==mode])
    data=dict(clock=spans,rows=[r for r in timings if r["trial"]=="all"],
              verified=sum(int(r["draws"]) for r in checked),scenes={})
    for name,marks in TICKS.items():
        rows=[r for r in checked if r["scene"]==name]
        def trace(t):
            parts=rows[t*12:t*12+12]
            def sums(a,b):
                return [sum(int(r[k]) for r in parts[a:b]) for k in ("triangles","draws","outside")]
            return [*sums(0,6),*sums(6,8),*sums(8,12),int(parts[7]["triangles"]),int(parts[9]["triangles"])]
        controls=table(root/f"{name}-control.csv")
        data["scenes"][name]=dict(marks=marks,series=[trace(t) for t in range(len(rows)//12)],
                                  changed=[r["pct8"] for r in controls])
    template=Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(template.replace("__DATA__",json.dumps(data,allow_nan=False)))


def publish(root,name):
    key="cull-"+name
    meta=["--settings","4K  ／  2× MSAA  ／  反射 1080p・4×",
          "--report",root/"index.html","--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
          "--command",f"python3 -I -S -B tools/gpu/cull-report.py {name} restore"]
    files=[root/f for f in ("samples.csv","summary.csv","selection.csv","clock.csv","revision.txt",
                            "clock-revision.txt","comparison.png")]
    for pattern in ("*.scene","*.json","*-control.csv","*-sample-*/render.txt","*-sample-*/*.png"):
        files.extend(sorted(root.glob(pattern)))
    hero=[root/f"water-sample-{mode}/0090.png" for mode in ("audit","world")]
    subprocess.run(["tools/gallery.sh","add",key,*hero,"--title","05　水面の向こうの街",
                    "--labels","視点別に選別","主画面だけで判定",
                    "--note","CPU版とGPU版は一致。右は意図的に選別を省いた場合です。",
                    *meta,"--attach",*(f for f in files if f not in hero)],check=True)
    subprocess.run(["tools/gallery.sh","add",key+"-motion",root/"water.mp4",
                    "--title","05　水面を横切る電線","--labels","視点別・主画面のみ・差分",
                    "--note","画面外の電線を描画候補から外すと、波の中の像も消えます。",
                    *meta,"--attach",root/"canopy.mp4"],check=True)


def restore(name,dest):
    restore_files(Path("target/windows-link/CULL-"+name),dest,["cull-"+name,"cull-"+name+"-motion"])
    page(dest)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args=parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root=Path("target/windows-link/CULL-"+args.name)
    if args.action=="restore":
        return restore(args.name,root)
    if args.action=="publish":
        return publish(root,args.name)
    if args.action=="fetch":
        for trial in ROUNDS:
            for scene in TICKS:
                fetch(root,scene,trial)
        clock(root,root.with_name(root.name+"-clock"))
    verify(root)
    if args.action=="report":
        for scene in TICKS:
            media(root,scene)
        ffmpeg(*(arg for s in TICKS for arg in ("-i",root/f"{s}.png")),
               "-filter_complex","vstack=3","-frames:v","1",root/"comparison.png")
        clock(root)
        page(root)


if __name__=="__main__":
    main()
