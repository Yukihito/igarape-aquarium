"""Measure and present marked frames retrieved by trial.py."""
import csv
import json
from pathlib import Path
import re
import runpy
import subprocess
import sys

here = Path(__file__).resolve().parent
trial = runpy.run_path(str(here / "trial.py"))
require = trial["require"]
traces = trial["obs"]["TRACES"]
base = Path("target/Bank-baseline01")
counts = "reuse bank height invalid absent mixed pure absent_other mixed_other minority weight255 candidate".split()
diff = "changed ge3 ge8 peak x y sum".split()


def rows(text):
    record = {"materials": {}, "effects": {}}
    for row in csv.reader(text.splitlines()):
        kind, name, *vals = row
        if kind == "reasons":
            record["reasons"] = list(map(int, [name, *vals]))
        elif kind == "mat":
            record["materials"][name] = dict(zip(counts, map(int, vals), strict=True))
        elif kind == "diff":
            record["effects"][name] = dict(zip(diff, map(int, vals), strict=True))
        else:
            raise ValueError(kind)
    record["totals"] = {key: sum(m[key] for m in record["materials"].values()) for key in counts}
    t = record["totals"]
    require(t["absent"] + t["mixed"] + t["pure"] == t["reuse"], "reuse classes")
    require(record["reasons"][1:5] == [t[k] for k in counts[:4]], "decision counts")
    require(sum(record["reasons"]) == 3840 * 2160, "not 4K")
    for tag, key in zip(("miss", "mix", "safe"), ("absent", "mixed", "candidate")):
        require(t[key] or not record["effects"][tag]["changed"], f"{key} changed without intervention")
    return record


def report(root):
    files = json.loads((root/"files-audit.json").read_text())
    baseline = base/"files-bank.json"
    reference = json.loads(baseline.read_text()) if baseline.exists() else {}
    exe = root.parent/"measure"
    subprocess.run(["rustc", "--edition", "2021", "-O", here/"measure.rs", "-o", exe], check=True)
    data = []
    for s in trial["scenes"]:
        cfg = (root/s/"render.txt").read_text()
        require(all(flag in cfg for flag in
                    ("QUALITY_HIGH", "MSAA_4", "WATER_DXR", "BANK_WAVES", "BANK_MENISCUS")), cfg)
        if reference:
            for name in (*traces, "input.scene"):
                require(reference[f"{s}-high/{name}"]["sha256"] == files[f"{s}/{name}"]["sha256"], name)
        for name in sorted(files):
            if not re.fullmatch(s+r"/\d{4}\.png", name):
                continue
            repeat = name[:-4]+"-repeat.png"
            require(files[name]["sha256"] == files[repeat]["sha256"], repeat)
            ref = base/name.replace("/", "-high/")
            cmd = [exe, root/name]
            if reference and ref.exists():
                trial["tr"]["check"](ref, reference[str(ref.relative_to(base))])
                cmd.append(ref)
            print(name, flush=True)
            frame = rows(subprocess.check_output(cmd, text=True))
            if reference:
                frame["baseline_match"] = reference[str(ref.relative_to(base))]["sha256"] == files[name]["sha256"]
                require(frame["baseline_match"], f"unexpected change to control: {name}")
            data.append(dict(path=name, **frame))
    require(len(data) == 12, "incomplete observations")
    (root/"metrics.json").write_text(json.dumps(data, indent=2))
    gallery(root, data)
    summary(root, data)


def summary(root, data):
    """Sum pixel observations, without giving a tiny pond a whole frame's weight."""
    results = {}
    for scene in [*trial["scenes"], "all"]:
        group = [f for f in data if scene == "all" or f["path"].startswith(scene + "/")]
        result = {"frames": len(group), "wet": sum(sum(f["reasons"][1:]) for f in group),
                  "no_hit": sum(f["reasons"][5] for f in group)}
        for key in counts:
            result[key] = sum(f["totals"][key] for f in group)
        for tag in ("miss", "mix", "safe"):
            peak = max(group, key=lambda f: f["effects"][tag]["peak"])
            result[tag] = {key: sum(f["effects"][tag][key] for f in group)
                           for key in ("changed", "ge3", "ge8", "sum")}
            result[tag].update({key: peak["effects"][tag][key] for key in ("peak", "x", "y")})
            result[tag]["frame"] = peak["path"]
        results[scene] = result
    (root/"summary.json").write_text(json.dumps(results, indent=2))


def gallery(root, data):
    template = (here/"index.html").read_text()
    (root/"index.html").write_text(template.replace("/*DATA*/", json.dumps(data)))
    shot = root/"bank/0145.png"
    trial["obs"]["ffmpeg"]("-i", shot, "-i", str(shot)+".reason.png", "-i", str(shot)+".owners.png",
                            "-filter_complex", "[0]scale=512:288[a];[1]scale=512:288[b];"
                            "[2]scale=512:288[c];[a][b][c]hstack=inputs=3", root/"overview.png")


if __name__ == "__main__":
    job, = sys.argv[1:]
    require(re.fullmatch("Reuse-[a-zA-Z0-9_-]+", job), "job")
    report(trial["d"]/job)
