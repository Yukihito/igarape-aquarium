"""Check equivalent ordered draw lists before comparing the two GPU timers."""
import argparse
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

cull = runpy.run_path(str(HERE/"cull-report.py"))
TICKS = cull["TICKS"]["walk"]
MODES = {"fxc":"", "shared":" DXC_SHARED", "wave":" DXC_WAVE"}
ROUNDS = ("sample", "1", "b1", "2", "b2", "3", "b3")


def fetch(root, trial):
    tag = "walk-"+trial
    get, names = [], []
    for mode in MODES:
        stem = tag+"-"+mode
        get.append(stem+".csv")
        get.extend(stem+"/"+f for f in ("device.txt", "render.txt", "frames.csv"))
        names.extend(stem+"/"+f for f in (*TRACES, "input.scene"))
        shots = TICKS if trial=="sample" else [20]
        for t in shots:
            dest = get if trial=="sample" and mode=="wave" else names
            dest.append(f"{stem}/{t:04}.png")
    retrieve(root, "experiments/"+root.name+"/", tag, get+names, get)


def verify(root, rounds=ROUNDS):
    expected, runs, fingerprints = {}, [], {}
    for line in (root/"compiler.txt").read_text().splitlines()[1:]:
        sha, filename = line.split()
        require(filename in ("shared.txt","wave.txt","shared.dxil","wave.dxil","cull.hlsl"), filename)
        require(transfer["digest"](root/filename)==sha, filename)
    for mode, count in (("shared",20), ("wave",4)):
        # Match the exact bytecode embedded in the replay (conditions.rs).
        ident = 0xcbf29ce484222325
        for b in (root/(mode+".dxil")).read_bytes():
            ident = ((ident ^ b)*0x100000001b3) & 0xffffffffffffffff
        fingerprints[mode] = f"{ident:016x}"
        code = (root/(mode+".txt")).read_text()
        require(code.count("call void @dx.op.barrier(")==count and
                ("call i32 @dx.op.wavePrefixOp" in code)==(mode=="wave"), mode)
    for trial in rounds:
        label = "walk-"+trial
        files = json.loads((root/f"files-{label}.json").read_text())
        sample = trial=="sample"
        tape = root/("walk.scene" if sample else "walk-time.scene")
        batch = trial.startswith("b")
        for mode, switch in MODES.items():
            tag = label+"-"+mode
            def match(key, val):
                require(expected.setdefault(key, val)==val, (tag,key))
            def sha(file):
                return files[tag+"/"+file]["sha256"]
            require(sha("input.scene")==transfer["digest"](tape), tag)
            for name in TRACES:
                match(name,sha(name))
            for t in TICKS if sample else [20]:
                match(t,sha(f"{t:04}.png"))
            flags = " GPU_CULL"+(" CHECK_CULL" if sample else "")+switch
            if batch:
                flags += " CULL_BATCH"
            checks, rows, alloc, road, config = cull["read_run"](root,"walk",trial,mode,flags=flags)
            if mode!="fxc":
                caps = [line for line in (root/(tag+".csv")).read_text().splitlines()
                        if line.startswith("wave,")]
                require(caps==["wave,96,1,32,32"], (tag,caps))
                blob, = re.findall(r"^selection_dxil=([a-f0-9]{16})$",config,re.M)
                require(fingerprints[mode]==blob, tag)
                config = config.replace("selection_dxil="+blob+"\n","")
            match("config",config)
            match("buffer",alloc)
            match("reuse",road)
            if sample:
                match("checks", checks)
            for r in rows:
                r["repeats"] = 64 if batch else 1
                r["us"] = round(1000*r["selection_ms"]/r["repeats"], 6)
                runs.append(r)
    require(len(set(fingerprints.values()))==2,"missing shader variant")
    print(len(expected["checks"]), "matched slots per shader,", len(runs), "timed frames")
    if rounds!=ROUNDS:
        return
    write_csv(root/"samples.csv",runs)
    write_csv(root/"selection.csv",expected["checks"])
    summary = []
    for n in (1,64):
        for mode in MODES:
            for trial in ("1","2","3","all"):
                group = [r for r in runs if r["repeats"]==n and r["mode"]==mode
                         and (trial=="all" or r["trial"].lstrip("b")==trial)]
                row = dict(repeats=n,mode=mode,trial=trial,frames=len(group))
                for k in ("us","gpu_ms","cpu_ms"):
                    row[k+"_p50"],row[k+"_p95"] = stats([r[k] for r in group])
                row["us_mean"] = round(statistics.fmean(r["us"] for r in group),6)
                row["below"] = sum(r["us"]<9.216 for r in group)
                row["above"] = sum(r["us"]>9.216 for r in group)
                summary.append(row)
    write_csv(root/"summary.csv",summary)


def page(root):
    checks = cull["table"](root/"selection.csv")
    shots = []
    for t in TICKS:
        slots = [r for r in checks if int(r["tick"])==t]
        shots.append(dict(t=t,draws=sum(int(r["draws"]) for r in slots),
                          triangles=sum(int(r["triangles"]) for r in slots)))
    data = dict(summary=cull["table"](root/"summary.csv"),shots=shots,
                commands=sum(int(r["draws"]) for r in checks))
    template = Path(__file__).with_suffix(".html").read_text()
    (root/"index.html").write_text(template.replace("__DATA__",json.dumps(data,allow_nan=False)))


def publish(root, name):
    hero = [root/f"walk-sample-wave/{t:04}.png" for t in (80,508)]
    files = [root/f for f in ("summary.csv","samples.csv","selection.csv","revision.txt",
                               "compiler.txt","shared.txt","wave.txt")]
    for pattern in ("*.json","*.scene","walk-sample-*/render.txt","walk-sample-wave/*.png"):
        files.extend(sorted(root.glob(pattern)))
    subprocess.run(["tools/gallery.sh","add","wave-"+name,*hero,
                    "--title","06　256人の待ち合わせ","--labels","歩いて近づく","水中を追う",
                    "--note","同じ景色を同じ順で描く。グループ全体の待ち合わせは20か所から4か所へ。",
                    "--settings","4K  ／  2× MSAA  ／  反射 1080p・4×",
                    "--decision","実験限定","--report",root/"index.html",
                    "--revision",(root/"revision.txt").read_text().splitlines()[0][:12],
                    "--command",f"python3 -I -S -B tools/gpu/wave-report.py {name} restore",
                    "--attach",*(f for f in files if f not in hero)],check=True)


def restore(name, dest):
    restore_files(Path("target/windows-link/WAVE-"+name),dest,["wave-"+name])
    page(dest)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("name")
    parser.add_argument("action",choices=("fetch","report","publish","restore"))
    args=parser.parse_args()
    require(re.fullmatch("[A-Za-z0-9_-]+",args.name),"invalid name")
    root=Path("target/windows-link/WAVE-"+args.name)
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
