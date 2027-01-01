"""Asase Windows quality audit. Run from the project root with python3 -I -S -B."""
import csv
import json
import runpy
import statistics
import sys
from pathlib import Path

obs = runpy.run_path(str(Path(__file__).with_name("observation.py")))
require = obs["require"]
stats = obs["stats"]
root = Path("target/return-quality08")
jobs = "experiments/Quality-return08/"
# The two close views reuse the poses from items 7 and 4.
views = {
    "walk": ("5 0 24 336", "0 look 147 -102\n1 keys 8\n225 mark"),
    "wind": ("15 0 24 456", "20 mark\n258 pause\n274 pause"),
    "body": ("1 22.4 24 156", "0 look -130 118\n0 zoom 0.06\n90 mark"),
    "escape": ("1 17.25 24 156", "0 look 13 120\n0 zoom -0.30\n45 tap 0 0\n90 mark"),
}
settings = {
    "normal": "QUALITY_NORMAL",
    "mirror": "MIRROR_1620 MSAA_2",
    "msaa": "MIRROR_1080 MSAA_4",
    "sun": "MIRROR_1080 MSAA_2 SUN_2",
    "high": "QUALITY_HIGH",
}


def prepare():
    root.mkdir(parents=True, exist_ok=True)
    # Item 8 measures the three raster settings in isolation.
    lines = ["@echo off", "setlocal", "set IGARAPE_GPU_STAGES=1", "set IGARAPE_NO_DXR=1"]
    for index, (view, (header, events)) in enumerate(views.items()):
        (root / f"{view}.scene").write_text(f"asase {header}\n{events}\n")
        # Reverse the ordering on every other shot.
        for mode in list(settings)[::1 if index % 2 == 0 else -1]:
            tag = f"{view}-{mode}"
            lines.extend([f"echo {tag}", "setlocal"])
            lines.extend(f"set IGARAPE_{opt}=1" for opt in settings[mode].split())
            lines += [f"asase.exe --observe {view}.scene {tag} > {tag}.csv",
                      "if errorlevel 1 exit /b 1", "endlocal"]
    (root / "matrix.cmd").write_bytes(("\r\n".join(lines) + "\r\n").encode("ascii"))


def fetch(view):
    get, traces = [], []
    if view == "long":
        get = ["long.csv"]
    elif view == "test":
        get = ["roundtrip.txt", "window.txt", "lifetimes.txt"]
    else:
        frame = int(views[view][1].split(" mark")[0].split()[-1])
        for mode in settings:
            tag = f"{view}-{mode}"
            get.append(tag + ".csv")
            get.extend(f"{tag}/{name}" for name in
                       ["render.txt", "device.txt", "frames.csv", f"{frame:04}.png"])
            traces.extend(f"{tag}/{name}" for name in [*obs["TRACES"], "input.scene"])
    obs["retrieve"](root, jobs, view, get + traces, get)


def timings():
    read_stages = runpy.run_path(str(Path(__file__).with_name("asase-results.py")))["timing_rows"]
    rows, totals = [], []
    for view, (header, events) in views.items():
        files = json.loads((root / f"files-{view}.json").read_text())
        digest = obs["transfer"]["digest"]
        for trace in [*obs["TRACES"], "input.scene"]:
            hashes = {files[f"{view}-{m}/{trace}"]["sha256"] for m in settings}
            require(len(hashes) == 1, f"{view} different {trace}")
        require(hashes == {digest(root / f"{view}.scene")}, f"{view} input")
        mark = int(events.split(" mark")[0].split()[-1])
        warmup, count = map(int, header.split()[-2:])
        ticks = [i for i in range(warmup, warmup + count) if not mark <= i <= mark + 2]
        samples = {}
        for mode in settings:
            tag = view + "-" + mode
            log = root / (tag + ".csv")
            frames = list(csv.DictReader((root / tag / "frames.csv").read_text().splitlines()))
            require(len(frames) == warmup + count and all(
                int(r["tick"]) == i and int(r["warmup"]) == int(i < warmup)
                for i, r in enumerate(frames)), f"{tag} incomplete")
            for key in ["frames.csv", "device.txt", "render.txt", f"{mark:04}.png"]:
                obs["transfer"]["check"](root / tag / key, files[tag + "/" + key])
            obs["transfer"]["check"](log, files[tag + ".csv"])
            msaa = 4 if mode in ("msaa", "high") else 2
            side = 4096 if mode in ("sun", "high") else 2048
            h = 1620 if mode in ("mirror", "high") else 1080
            lines = log.read_text().splitlines()
            for prefix in [f"lighting,{side},{side},{4*side*side},1152,384,1769472",
                           f"scene,{msaa},", f"mirror,{16*h//9},{h},4,4,",
                           "raster,3840,2160,3840,2160,"]:
                require(sum(s.startswith(prefix) for s in lines) == 1, f"{tag} {prefix}")
            passes = read_stages(log, frames)
            samples[mode] = [float(frames[i]["gpu_ms"]) for i in ticks]
            med, p95 = stats(samples[mode])
            stage = {k: stats([passes[i][k] for i in ticks])[0] for k in passes[0]}
            rows.append(dict(view=view, mode=mode, n=len(ticks), median=med, p95=p95, **stage))
        medians = {m: stats(v)[0] for m, v in samples.items()}
        base = medians["normal"]
        costs = {m: round(medians[m] - base, 5) for m in ("mirror", "msaa", "sun")}
        estimate = round(base + sum(costs.values()), 5)
        actual = medians["high"]
        # Repeat the calculation at each corresponding tick, to check the
        # effect of aggregating scenes with very different costs within a shot.
        residuals = [a - (r + m + s - 2 * n) for n, r, m, s, a in zip(
            *(samples[k] for k in ("normal", "mirror", "msaa", "sun", "high")), strict=True)]
        row = dict(view=view, normal=base, **costs, estimate=estimate, high=actual,
                   residual=round(actual-estimate, 5), paired_median=stats(residuals)[0],
                   p95=stats(samples["high"])[1])
        totals.append(row)
        print(row)
    obs["write_csv"](root / "timing.csv", rows)
    obs["write_csv"](root / "combination.csv", totals)


def soak():
    with (root / "long.csv").open() as f:
        frames = list(csv.DictReader(s for s in f if s.startswith("tick,") or s[:1].isdigit()))
    require(len(frames) == 108000, "expected six full laps")
    switches, resizes = [], []
    for i, r in enumerate(frames):
        sec = i // 60 % 300
        high = not (180 <= sec < 280 and sec % 10 < 5)
        w, h = (3840, 2160)
        if 150 <= sec < 170 and not sec % 2:
            w, h = (1920, 1080) if sec % 4 else (1537, 865)
        expected = [i, w, h, 4 if high else 2, (w*(2+high)+3)//4, 4096 if high else 2048]
        require([int(r[k]) for k in ("tick", "w", "h", "samples", "mirror_w", "sun")] == expected
                and float(r["gpu_ms"]) > 0 and 0 < int(r["local_bytes"]) < int(r["budget_bytes"]),
                f"bad sample {i}")
        if i:
            prev = frames[i-1]
            require(float(r["elapsed_s"]) > float(prev["elapsed_s"]), "clock")
            if r["samples"] != prev["samples"]:
                require(r["reuse"] == "0", f"stale road {i}")
                switches.append(r)
            if r["w"] != prev["w"]:
                resizes.append(r)
    require(len(switches) == len(resizes) == 120, "switch count")
    def metrics(chunk):
        values = [float(r["work_ms"]) for r in chunk]
        return dict(n=len(values), gpu=stats([float(r["gpu_ms"]) for r in chunk])[0],
                    work=stats(values)[0], p95=stats(values)[1], worst=max(values),
                    over=sum(v > 1000/60 for v in values))

    stable = [r for prev, r in zip(frames, frames[1:])
              if r["w"] == prev["w"] == "3840" and r["samples"] == prev["samples"]]
    print("unchanged 4K", metrics(stable))
    profile = []
    for count in ("2", "4"):
        starts = [int(r["tick"]) for r in switches if r["samples"] == count]
        for offset in range(-2, 15):
            block = [frames[t + offset] for t in starts]
            profile.append(dict(samples=count, offset=offset,
                                reuse=sum(int(r["reuse"]) for r in block),
                                **metrics(block)))
    obs["write_csv"](root / "profile.csv", profile)
    laps = []
    for i in range(6):
        part = frames[i*18000:(i+1)*18000]
        # Sample the same second in every interval, after the road is baked.
        memory = [int(r["local_bytes"])/2**20 for r in part[::60]]
        lap = dict(lap=i+1, peak=max(memory), low=stats(memory[184:280:10])[0],
                   high=stats(memory[189:280:10])[0], end=memory[-1],
                   **metrics([r for r in part if r["scene"] != "resize" and r["tick"] != "0"]))
        laps.append(lap)
        print(lap)
    for name, data in [("normal", [r for r in switches if r["samples"] == "2"]),
                       ("high", [r for r in switches if r["samples"] == "4"]),
                       ("resize", resizes), ("all", frames)]:
        print(name, metrics(data), "allocation", stats([float(r["resize_ms"]) for r in data]))
    print("elapsed", float(frames[-1]["elapsed_s"]) + float(frames[-1]["work_ms"])/1000,
          "budget MiB", min(int(r["budget_bytes"]) for r in frames)/2**20)
    # Pair neighbouring five-second holds at the same viewpoint. Skip the
    # first second every time to keep allocation and the road bake separate.
    pairs = []
    for lo, hi in zip(switches[::2], switches[1::2], strict=True):
        def hold(s):
            tick = int(s["tick"])
            block = frames[tick+60:tick+300]
            require(all(r["reuse"] == "1" and r["samples"] == s["samples"]
                        for r in block), f"unstable idle interval {tick}")
            return statistics.median(float(r["gpu_ms"]) for r in block)
        n, h = hold(lo), hold(hi)
        pairs.append(dict(tick=lo["tick"], normal=n, high=h, delta=round(h-n, 5)))
    print("paired idle holds", [stats([p[k] for p in pairs]) for k in ("normal", "high", "delta")])
    obs["write_csv"](root / "pairs.csv", pairs)
    obs["write_csv"](root / "laps.csv", laps)
    obs["write_csv"](root / "switches.csv", switches)


def tests():
    log = (root / "roundtrip.txt").read_text()
    captures = [r for r in csv.reader(log.splitlines()) if r and r[0] == "paused"]
    require(len(captures) == 12, "incomplete paused comparison")
    for i, (_, turn, tick, count, kind, status) in enumerate(captures):
        require(int(turn) == i // 2 and int(count) == (4 if i % 4 >= 2 else 2)
                and (int(tick) > 0) == bool(i % 2)
                and kind == ("cached" if i % 2 else "live")
                and status == ("reference" if i < 4 else "match"), f"paused image {i}")
    require("paused MSAA and sun map OK" in (root / "window.txt").read_text(), "window")
    require("lifetimes,D3D12,30,OK" in (root / "lifetimes.txt").read_text(), "lifetimes")
    print("4 references, 8 matching frames, hidden window and lifetimes OK")


if __name__ == "__main__":
    if sys.argv[1:2] == ["fetch"]:
        for label in sys.argv[2:]:
            fetch(label)
    elif sys.argv[1:] == ["tests"]:
        tests()
    elif sys.argv[1:] == ["prepare"]:
        prepare()
    elif sys.argv[1:] == ["soak"]:
        soak()
    elif sys.argv[1:] == ["timings"]:
        timings()
    else:
        sys.exit("prepare | fetch long walk wind body escape test | soak | timings | tests")
