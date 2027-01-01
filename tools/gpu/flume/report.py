"""DFG cylinder wake and analytic shear decay. Standard library only."""
import argparse
import csv
import json
import math
from pathlib import Path
import re
import statistics as stats
import subprocess
import sys

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from observation import require, restore_files, retrieve, transfer, write_csv

RUNS = dict(steady=(40,25,20), coarse=(20,25,100), middle=(40,25,100),
            half=(40,50,100), fine=(60,25,100), matched=(20,50,100), refined=(60,50,100))
RUNS.update({f"shear-{d}-{r}":(d,r,0) for d,r,_ in list(RUNS.values())[1:]})
FIELDS = ("steady","middle","refined")
FILES = [s+".csv" for s in RUNS]+[s+".uv" for s in FIELDS]+["revision.txt"]


def fetch(root):
    retrieve(root, "experiments/"+root.name+"/", "channel", FILES, FILES)


def frequency(rows):
    # Crossing the same phase with the same sign excludes the drag harmonic.
    zeros = [a["t"]-a["cl"]*(b["t"]-a["t"])/(b["cl"]-a["cl"])
             for a,b in zip(rows,rows[1:]) if a["cl"]<=0<b["cl"]]
    require(len(zeros)>=6, "too few lift cycles")
    return (len(zeros)-1)/(zeros[-1]-zeros[0])


def analyse(root):
    manifest = json.loads((root/"files-channel.json").read_text())
    for name in FILES:
        transfer["check"](root/name, manifest[name])
    for name in FIELDS:
        require((root/(name+".uv")).stat().st_size==161*440*82*4,name)
    result,series=[],{}
    for name,(d,rate,reynolds) in RUNS.items():
        with (root/(name+".csv")).open() as fh:
            rows=[{k:float(v) for k,v in row.items()} for row in csv.DictReader(fh)]
        require(len(rows)==(1401 if reynolds else 101), name)
        for i,r in enumerate(rows):
            require(all(math.isfinite(v) for v in r.values()) and
                    (r["d"],r["rate"],r["re"],r["tick"],r["t"])==
                    (d,rate,reynolds,i*d*rate//10,i/10) and r["gpu_ms"]>0,(name,i))
        gpu=sum(r["gpu_ms"] for r in rows[1:])
        cells=22*d*41*d//10 if reynolds else 32*d
        record=dict(name=name,d=d,dt=1/(d*rate),re=reynolds,gpu_ms=round(gpu,3),
                    mlups=round(cells*rows[-1]["tick"]/gpu/1000,2),
                    st="",cd="",cl="",flux_gap="",rel_l2="")
        if reynolds:
            tail=rows[1000:]
            steady=reynolds==20
            reduce=stats.mean if steady else max
            record.update(st="" if steady else round(frequency(tail),6),
                          cd=round(reduce(r["cd"] for r in tail),6),
                          cl=round(reduce(r["cl"] for r in tail),6),
                          flux_gap=round(stats.mean(r["flux_out"]-r["flux_in"] for r in tail),7))
            series[name]=[[r["cd"],r["cl"]] for r in rows]
        else:
            record["rel_l2"]=rows[-1]["rel_l2"]
        result.append(record)
    write_csv(root/"summary.csv",result)
    return result,series
