"""Match FIFO histories, convert the two clocks and compare identical input."""
import argparse
import csv
import json
from pathlib import Path
import re
import statistics
import struct
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from observation import TRACES, require, restore_files, retrieve, stats, transfer, write_csv

SHOTS = dict(resize=[20,38,59,62,84,90,165], sample=[80,331,421,444,508,635,697,751])
ROUNDS = (*SHOTS, "1", "2", "3", "paced")
DEPTHS = (1,2,3)
SIZES = [(36,1537,865),(37,1920,1080),(62,1537,865),(88,3840,2160)]


def fetch(root, trial):
    names, get = [], []
    for d in DEPTHS:
        stem = f"{trial}-{d}"
        get.append(stem+".csv")
        get.extend(stem+"/"+f for f in ("render.txt","frames.csv","device.txt"))
        names.extend(stem+"/"+f for f in (*TRACES,"input.scene"))
        for t in SHOTS.get(trial,[20]):
            wanted = trial in SHOTS and d==2
            (get if wanted else names).append(f"{stem}/{t:04}.png")
    retrieve(root,"experiments/"+root.name+"/",trial,get+names,get)


def table(path):
    with path.open() as f:
        return list(csv.DictReader(f))


def calibration(sync):
    # Subtract the origin as integers. Absolute ticks exceed the precision of double.
    (g0,hz,c0),(g1,h1,c1) = sync
    g0,g1,hz,c0,c1 = int(g0),int(g1),int(hz),float(c0),float(c1)
    require(int(h1)==hz and hz>0 and c1>c0 and g1>g0,("invalid GPU calibration",sync))
    drift = 1000*((g1-g0)/hz-(c1-c0))
    def clock(t):
        return 1000*(c0+(int(t)-g0)*(c1-c0)/(g1-g0))
    return clock,drift


def read_run(root, trial, depth, *, queue_mode=None):
    tag = f"{trial}-{queue_mode or depth}"
    folder = root/tag
    size = "3840x2160 / MSAA 2 / mirror 4"
    require((folder/"device.txt").read_text().startswith(
        size+" / NVIDIA GeForce RTX 4070 Ti SUPER / Direct3D 12"),tag)
    extra = {"resize":" FLIGHT_RESIZE","paced":" FLIGHT_60"}.get(trial,"")
    if queue_mode:
        extra = " ASYNC_"+queue_mode
    flags = f"diagnostics=GPU_STAGES FLIGHT_{depth}{extra} MIRROR_1080 MSAA_2\n"
    config = (folder/"render.txt").read_text()
    require(flags in config and "target="+size in config,tag)
    frames = table(folder/"frames.csv")
    with (root/(tag+".csv")).open() as f:
        data = list(csv.reader(f))
    def log(key):
        return [r[1:] for r in data if r and r[0]==key]
    count = 1140 if queue_mode else (180 if trial=="resize" else 780)
    timings = log("flight")
    header,*passes = log("passes")
    require(len(frames)==len(timings)==len(passes)==count,tag)
    retired, = log("retired")
    require(list(map(int,retired[:3]))==[depth,count,count],tag)
    resizes = [list(map(int,r)) for r in log("resized")]
    require([tuple(row[:3]) for row in resizes]==(SIZES if trial=="resize" else []),tag)
    require(all(0<row[3]<=depth for row in resizes),tag)
    clock,drift = calibration(log("sync"))
    hz = int(log("sync")[0][1])
    previous = None
    samples, history = [], []
    for t, (f,row,p) in enumerate(zip(frames,timings,passes,strict=True)):
        tick,serial,queued,inp,encoded,sent,logged,wait,shared,begin,end,ready,imports,sky,pair = row
        require(int(tick)==int(f["tick"])==t and int(f["warmup"])==int(t<24),tag)
        require(int(serial)==int(timings[0][1])+t and 0<=int(queued)<depth,(tag,t))
        require(int(pair)==(2 if t%2==0 else 0), (tag,t))
        reuse = int(f["road_reused"])
        require(bool(int(imports)&512)==bool(reuse),(tag,t))
        history.append((int(imports),int(sky),int(pair),reuse))
        start,finish = clock(begin),clock(end)
        inp,encoded,sent,logged,ready = [1000*float(x) for x in (inp,encoded,sent,logged,ready)]
        cpu,gpu = float(f["cpu_ms"]),float(f["gpu_ms"])
        require(inp<=encoded<=sent<=logged<=ready and start<finish and
                abs(cpu-(encoded-inp))<.00001 and abs(1000*(int(end)-int(begin))/hz-gpu)<.00001,
                (tag,t,"timestamps"))
        require(abs(sum(map(float,p))-gpu)<.00001 and len(p)==len(header), (tag,t,"passes"))
        require(start>=inp-.1 and finish<=ready+.1 and (previous is None or start>=previous-.01),
                (tag,t,"calibration",start,inp,finish,ready,previous))
        if t>=24 and trial not in SHOTS:
            samples.append(dict(trial=trial,depth=depth,tick=t,queued=int(queued),sky=int(sky),input_ms=inp,
                encoded_ms=encoded,sent_ms=sent,gpu_start_ms=start,gpu_end_ms=finish,
                cpu=cpu,gpu=gpu,log=logged-sent,wait=float(wait)*1000,shared=float(shared)*1000,
                gap=start-previous,interval=finish-previous,latency=finish-inp,
                overlap=max(0,min(previous,encoded)-inp)))
        previous = finish
    meta = dict(trial=trial,depth=depth,frames=count,bytes=int(retired[3]),drift_ms=round(drift,6),
                sky_changes=sum(a[1]!=b[1] for a,b in zip(history,history[1:])),
                road_hits=sum(r[3] for r in history),resizes=len(resizes),
                pending="/".join(str(r[3]) for r in resizes))
    return samples,history,meta,re.sub(r"input=.*\n","",config.replace(flags,""))


def verify(root, rounds=ROUNDS):
    expected, samples, metadata = {}, [], []
    for trial in rounds:
        resize = trial=="resize"
        scene = "resize" if resize else "walk"
        tape = root/((scene if trial in SHOTS else "walk-time")+".scene")
        files = json.loads((root/f"files-{trial}.json").read_text())
        for d in DEPTHS:
            tag = f"{trial}-{d}"
            def match(key,val):
                require(expected.setdefault(key,val)==val,(tag,key))
            def sha(name):
                return files[tag+"/"+name]["sha256"]
            require(sha("input.scene")==transfer["digest"](tape),tag)
            for name in TRACES:
                match((scene,name),sha(name))
            for t in SHOTS.get(trial,[20]):
                shot = f"{t:04}.png"
                match((scene,t),sha(shot))
                if d==2 and trial in SHOTS:
                    size = (3840,2160)
                    for i,w,h in SIZES:
                        if resize and t>=i:
                            size = (w,h)
                    with (root/tag/shot).open("rb") as png:
                        require(struct.unpack(">II",png.read(24)[16:])==size,(tag,t))
            timed,history,meta,config = read_run(root,trial,d)
            match("config",config)
            match((scene,"history"),history)
            samples.extend(timed)
            metadata.append(meta)
    print("Matched",len(metadata),"runs,",len(samples),"timed frames")
    if rounds!=ROUNDS:
        return
    summary = []
    for trial in ("1","2","3","all","paced"):
        for d in DEPTHS:
            rows = [r for r in samples if r["depth"]==d and
                    (r["trial"]!="paced" if trial=="all" else r["trial"]==trial)]
            mean = statistics.fmean(r["interval"] for r in rows)
            row = dict(trial=trial,depth=d,frames=len(rows),mean=round(mean,5),rate=round(1000/mean,3))
            for key in ("interval","latency","cpu","wait","shared","gpu","gap","log","overlap"):
                row[key],row[key+"_p95"] = stats([r[key] for r in rows])
            row["shared_count"] = sum(r["shared"]>0 for r in rows)
            row["over16"] = sum(r["latency"]>1000/60 for r in rows)
            summary.append(row)
    write_csv(root/"samples.csv",samples)
    write_csv(root/"summary.csv",summary)
    write_csv(root/"runs.csv",metadata)


def page(root):
    rows = table(root/"samples.csv")
    fields = ("input_ms","encoded_ms","sent_ms","gpu_start_ms","gpu_end_ms","shared","sky")
    chart = {}
    for r in rows:
        if r["trial"] in ("1","paced"):
            chart.setdefault(r["trial"]+r["depth"],[]).append([round(float(r[k]),5) for k in fields])
    data = dict(summary=table(root/"summary.csv"),runs=table(root/"runs.csv"),
                chart=chart,shots=SHOTS,sizes=SIZES)
    template = Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(template.replace("__DATA__",json.dumps(data,allow_nan=False)))


def publish(root, name):
    hero = [root/f"sample-2/{t:04}.png" for t in (331,508)]
    files = [root/f for f in ("summary.csv","samples.csv","runs.csv","revision.txt")]
    for pattern in ("*.json","*.scene","sample-*/render.txt","resize-*/render.txt",
                    "sample-2/*.png","resize-2/*.png","*-*/frames.csv","*.csv"):
        files.extend(sorted(root.glob(pattern)))
    files = list(dict.fromkeys(f for f in files if f not in hero))
    subprocess.run(["tools/gallery.sh","add","flight-"+name,*hero,
                    "--title","07　次の一枚をいつ始めるか","--labels","歩いて近づく","接写で追う",
                    "--note","1〜3フレームの実測時系列。入力から水面の像が描き終わるまでを追う。",
                    "--settings","4K  ／  2× MSAA  ／  反射 1080p・4×",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/flight-report.py {name} restore",
                    "--attach",*files],check=True)


def restore(name, dest):
    restore_files(Path("target/windows-link/FLIGHT-"+name),dest,["flight-"+name])
    page(dest)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args=parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root=Path("target/windows-link/FLIGHT-"+args.name)
    if args.action=="restore":
        return restore(args.name,root)
    if args.action=="publish":
        return publish(root,args.name)
    if args.action=="fetch":
        for trial in ROUNDS:
            fetch(root,trial)
    verify(root)
    if args.action=="report":
        page(root)


if __name__=="__main__":
    main()
