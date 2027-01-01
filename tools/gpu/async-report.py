"""Compare the complete interval of both queues, including the GPU wait."""
import argparse
import csv
import json
from pathlib import Path
import re
import runpy
import statistics
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from observation import TRACES, require, restore_files, retrieve, stats, transfer, write_csv

flight = runpy.run_path(str(HERE/"flight-report.py"))
SHOTS = flight["SHOTS"]["sample"]+[850,960,1090]
ROUNDS = ("sample","1","2","3")
MODES = ("BASE","SERIAL","WAVES")


def fetch(root, trial):
    names, get = [], []
    for mode in MODES:
        stem = f"{trial}-{mode}"
        get.append(stem+".csv")
        get.extend(stem+"/"+f for f in ("render.txt","frames.csv","device.txt"))
        names.extend(stem+"/"+f for f in (*TRACES,"input.scene"))
        for tick in SHOTS if trial=="sample" else [20]:
            dest = get if trial=="sample" and mode=="WAVES" else names
            dest.append(f"{stem}/{tick:04}.png")
    retrieve(root,"experiments/"+root.name+"/",trial,get+names,get)


def queue_samples(root, trial, mode):
    samples,history,meta,config = flight["read_run"](root,trial,1,queue_mode=mode)
    tag = f"{trial}-{mode}"
    with (root/(tag+".csv")).open() as f:
        data = list(csv.reader(f))
    def log(key):
        return [r[1:] for r in data if r and r[0]==key]
    direct,_ = flight["calibration"](log("sync"))
    compute = direct
    if mode!="BASE":
        compute,drift = flight["calibration"](log("computeClock"))
        # Compare the calibrated time spans, not the absolute GPU counters.
        meta["compute_drift_ms"] = round(drift,6)
    else:
        require(not log("computeClock"),tag)
        meta["compute_drift_ms"] = ""
    header,*passes = log("passes")
    require(header[:3]==["prepare","shadow","mirror"],tag)
    parallel = log("queues")
    require(len(parallel)==len(history), tag)
    meta["mode"] = mode
    del meta["depth"]
    flags = []
    for i,(q,f,p) in enumerate(zip(parallel,log("flight"),passes,strict=True)):
        tick,number,grid,*ticks = q
        require(int(tick)==i and int(number)==MODES.index(mode)+1 and grid in ("0","1"),(tag,i))
        flags.append(int(grid))
        prep,shadow = map(float,p[:2])
        start,finish = direct(f[9]),direct(f[10])
        launch,wave,stop = map(compute,ticks[:3])
        mirror,join = map(direct,ticks[3:])
        # A queue timestamp brackets a region of recorded work, not occupancy.
        require(start<=mirror<=join<=finish and launch<=wave<=stop<=join+.05,(tag,i,q))
        if mode=="BASE":
            require(start<=launch and stop<=mirror,(tag,i))
        if mode=="SERIAL":
            require(stop<=start+.05,(tag,i,"early wait"))
        if trial=="sample" or i<24:
            continue
        row = samples[i-24]
        require(row["tick"]==i and row["queued"]==0,(tag,i))
        first = min(start,launch)
        require(first>=row["input_ms"]-.05,(tag,i,"GPU before input"))
        overlap = max(0,min(stop,mirror)-max(launch,start)) if mode!="BASE" else 0
        # The BASE interval before the grid includes plant wind. Only compare
        # the isolated grid across modes. Both extra queues run identical work.
        row.update(mode=mode,grid=int(grid),span=finish-first,
                   wave_ms=stop-wave if int(grid) else 0,water_ms=stop-launch,
                   intersect=overlap,boundary=join-mirror,
                   input_ready=row["latency"],submit=row["sent_ms"]-row["encoded_ms"],
                   wall=1000*float(f[11])-row["input_ms"],
                   graphics_start=start-first,water_start=launch-first,
                   wave_start=wave-first,water_end=stop-first,shadow_start=start+prep-first,
                   mirror_start=start+prep+shadow-first,mirror_end=mirror-first,joined=join-first)
        del row["depth"],row["overlap"],row["latency"]
    return samples,history,meta,config,flags


def verify(root, rounds=ROUNDS):
    expected, samples, metadata = {}, [], []
    for trial in rounds:
        tape = root/("walk.scene" if trial=="sample" else "walk-time.scene")
        files = json.loads((root/f"files-{trial}.json").read_text())
        for mode in MODES:
            tag = f"{trial}-{mode}"
            def match(key,val):
                require(expected.setdefault(key,val)==val,(tag,key))
            def sha(name):
                return files[tag+"/"+name]["sha256"]
            require(sha("input.scene")==transfer["digest"](tape),tag)
            for name in TRACES:
                match(name,sha(name))
            for t in SHOTS if trial=="sample" else [20]:
                match(t,sha(f"{t:04}.png"))
            timed,history,meta,config,grid = queue_samples(root,trial,mode)
            match("config",config)
            match("history",history)
            match("grid",grid)
            match("buffers",meta["bytes"])
            samples.extend(timed)
            metadata.append(meta)
    print("Matched",len(metadata),"runs,",len(samples),"timed frames")
    if rounds!=ROUNDS:
        return
    summary = []
    for scene in ("all","grid","skip","walk","close","return","sky","water"):
        for trial in ("all","1","2","3"):
            for mode in MODES:
                def region(r):
                    t = r["tick"]
                    return dict(all=True,grid=r["grid"],skip=not r["grid"],walk=t<424,
                                close=424<=t<676,**{"return":676<=t<780},sky=780<=t<960,
                                water=t>=960)[scene]
                rows = [r for r in samples if r["mode"]==mode and
                        (trial=="all" or r["trial"]==trial) and region(r)]
                require(rows,(scene,trial,mode))
                row = dict(scene=scene,trial=trial,mode=mode,frames=len(rows))
                for key in ("interval","span","wave_ms","water_ms","intersect","boundary",
                            "input_ready","submit","cpu","wall"):
                    values = [r[key] for r in rows]
                    row[key+"_mean"] = round(statistics.fmean(values),6)
                    row[key],row[key+"_p95"] = stats(values)
                ends = [r for r in rows if r["grid"] and r["mode"]=="WAVES"]
                row["before_shadow"] = sum(r["water_end"]<=r["shadow_start"] for r in ends)
                row["during_shadow"] = sum(r["shadow_start"]<r["water_end"]<=r["mirror_start"] for r in ends)
                row["later"] = len(ends)-row["before_shadow"]-row["during_shadow"]
                row["margin_mean"] = (round(statistics.fmean(
                    r["mirror_end"]-r["water_end"] for r in ends),6) if ends else "")
                summary.append(row)
    write_csv(root/"samples.csv",samples)
    write_csv(root/"summary.csv",summary)
    write_csv(root/"runs.csv",metadata)


def page(root):
    table = flight["table"]
    timeline = {}
    fields = ("span","graphics_start","shadow_start","mirror_start","mirror_end",
              "joined","water_start","wave_start","water_end","grid")
    for r in table(root/"samples.csv"):
        if r["trial"]=="1":
            timeline.setdefault(r["mode"],[]).append([round(float(r[k]),5) for k in fields])
    data = dict(summary=table(root/"summary.csv"),chart=timeline,shots=SHOTS)
    html = Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(html.replace("__DATA__",json.dumps(data,allow_nan=False)))


def publish(root,name):
    hero = [root/f"sample-WAVES/{t:04}.png" for t in (331,850)]
    files = [root/"revision.txt"]
    for pattern in ("*.json","*.scene","*-*/render.txt","sample-WAVES/*.png",
                    "*-*/frames.csv","*-*/device.txt","*.csv"):
        files.extend(sorted(root.glob(pattern)))
    subprocess.run(["tools/gallery.sh","add","async-"+name,*hero,
                    "--title","08　波ができるまでに","--labels","水面を見下ろす","空を見上げる",
                    "--note","波の計算を別のキューに送り、影や鏡像の描画とどこまで重なるかを測る。",
                    "--settings","4K  ／  2× MSAA  ／  反射 1080p・4×",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/async-report.py {name} restore",
                    "--attach",*(f for f in files if f not in hero)],check=True)


def restore(name,dest):
    restore_files(Path("target/windows-link/ASYNC-"+name),dest,["async-"+name])
    page(dest)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args = parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root = Path("target/windows-link/ASYNC-"+args.name)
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
