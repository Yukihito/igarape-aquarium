"""Analyse the matched replays and the separate, paced 4K endurance test."""
import csv
import math
import runpy
import statistics
import subprocess
import sys
from pathlib import Path

trace = runpy.run_path(str(Path(__file__).with_name("animal-trace.py")))

SCENES = "entry walk escape tracks discovery wind hunt shafts flats exposure".split()
BUDGET = 1000 / 60


def write(path, rows):
    with path.open("w", newline="") as out:
        writer = csv.DictWriter(out, fieldnames=rows[0].keys(), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def measured(rows, *keys):
    result = {"n": len(rows)}
    for key in keys:
        data = sorted(float(r[key]) for r in rows)
        if not data or not all(math.isfinite(x) and x >= 0 for x in data):
            raise ValueError(f"Invalid {key}")
        result[key + "_p50"] = round(statistics.median(data), 4)
        for p in (95, 99, 100):
            result[f"{key}_p{p}"] = round(data[math.ceil(len(data) * p / 100) - 1], 4)
        result[key + "_over60"] = sum(x > BUDGET for x in data)
    return result


def rows(path):
    with path.open() as f:
        yield from csv.DictReader(f)


def sequence(folder):
    script = (folder / "input.scene").read_text()
    commands = [line.partition("#")[0].split() for line in script.splitlines()]
    header = next(row for row in commands if row)
    warm, count = map(int, header[3:])
    device = (folder / "device.txt").read_text().strip()
    if not device.startswith("2304x1296 / MSAA 2 / mirror 4 / "):
        raise ValueError(device)
    frames = list(rows(folder / "frames.csv"))
    if len(frames) != warm + count or any(
            int(r["tick"]) != i or int(r["warmup"]) != int(i < warm) or not 0 < float(r["gpu_ms"]) < math.inf
            for i, r in enumerate(frames)):
        raise ValueError(f"Bad frame sequence in {folder}")
    return script, frames, [f"{int(c[0]):04d}.png" for c in commands if c[1:] == ["mark"]]


def render_conditions(folder, count):
    manifest = folder / "render.txt"
    effects = folder / "effects.csv"
    if not manifest.exists() and not effects.exists():
        return None  # Older captures have no reliable record of the initial switches.
    if not manifest.is_file() or not effects.is_file():
        raise ValueError(f"Incomplete rendering record in {folder}")
    fields = dict(line.split("=", 1) for line in manifest.read_text().splitlines())
    required = {"render", "app", "step", "input", "backend", "flags", "diagnostics", "target",
                "maps", "probes", "micro", "culling", "road_cache"}
    if (fields.keys() != required or fields["render"] != "1" or fields["app"] != "asase"
            or fields["backend"] not in ("metal", "d3d12")
            or not (folder / "device.txt").read_text().startswith(fields["target"] + " / ")):
        raise ValueError(f"Unexpected render.txt in {folder}")
    timeline = list(rows(effects))
    columns = "tick paused grain spill adaptation focus_drift dof bounce maps probes micro probes_requested".split()
    if len(timeline) != count or any(list(r) != columns or r["tick"] != str(i)
            or any(r[k] not in ("0", "1") for k in columns[1:]) for i, r in enumerate(timeline)):
        raise ValueError(f"Bad effects timeline in {folder}")
    return fields, timeline


def compare_conditions(left, right, count):
    a, b = (render_conditions(folder, count) for folder in (left, right))
    if a is None or b is None:
        return "unrecorded"
    # A film can mark different frames from the measurement using the same motion.
    # Windows timing instrumentation is independent of Metal's tracing switches.
    ignore = {"backend", "input"}
    if a[0]["backend"] != b[0]["backend"]:
        ignore.add("diagnostics")
    different = sorted(k for k, v in a[0].items() if k not in ignore and v != b[0][k])
    for tick, (old, new) in enumerate(zip(a[1], b[1], strict=True)):
        if old != new:
            names = ", ".join(k for k in old if old[k] != new[k])
            raise ValueError(f"Rendering differs at tick {tick} ({names}): {left} vs {right}")
    if different:
        raise ValueError(f"Rendering differs ({', '.join(different)}): {left} vs {right}")
    return "matched"


def compare(mac, pc, count):
    conditions = compare_conditions(mac, pc, count)
    def paired(name):
        return zip(rows(mac / name), rows(pc / name), strict=True)

    largest = {"camera": 0., "direction": 0., "tap": 0.}

    def check(a, b, label, *fields):
        for field in fields:
            d = abs(float(a[field]) - float(b[field]))
            if not d <= 1e-5:
                raise ValueError(f"{mac} {a['tick']} {label} {field} delta {d}")
            largest[label] = max(largest[label], d)

    for name in ("selection", "camera", "contact"):
        i = -1
        for i, (a, b) in enumerate(paired(name + ".csv")):
            if a["tick"] != str(i) or a["tick"] != b["tick"]:
                raise ValueError(f"Bad {name} timeline at {i}")
            if name == "selection":
                valid = a == b
            elif name == "camera":
                valid = a["time"] == b["time"]
                check(a, b, "camera", *"xyz")
                check(a, b, "direction", "forward_x", "forward_y", "forward_z")
            else:
                valid = all(a[k] == b[k] for k in ("tap_time", "steps", "escaping", "prints"))
                if a["tap_time"]:
                    check(a, b, "tap", "tap_x", "tap_z")
            if not valid:
                raise ValueError(f"{mac} {name} differs at {i}")
        if i + 1 != count:
            raise ValueError(f"Missing {name} records")
    deltas = {key: float(f"{val:.6g}") for key, val in largest.items()}
    return {**deltas, "conditions": conditions, **trace["compare_animals"](mac, pc, count)}


def image_delta(left, right):
    # Keep 8-bit RGB throughout. Each byte is one absolute channel difference.
    data = subprocess.check_output([
        "ffmpeg", "-v", "error", "-i", str(left), "-i", str(right), "-filter_complex",
        "[0:v]format=gbrp[l];[1:v]format=gbrp[r];[l][r]blend=all_mode=difference",
        "-f", "rawvideo", "-pix_fmt", "gbrp", "-"])
    if len(data) != 2304 * 1296 * 3:
        raise ValueError(f"Unexpected image size at {left}")
    return sum(data) / len(data), max(data), len(data) - data.count(0)


def difference(left, right):
    return round(image_delta(left, right)[0], 6)


def matched(root):
    times, deltas, pictures = [], [], []
    for scene in SCENES:
        ref = None
        for n in range(1, 4):
            pair = []
            for side in ("mac", "win"):
                folder = root / f"{side}{n}-{scene}"
                script, frames, marks = sequence(folder)
                if ref is not None and ref != script:
                    raise ValueError(f"Different tape in {folder}")
                ref = script
                selected = [r for r in frames if r["warmup"] == "0"]
                times.append(dict(scene=scene, side=side, run=n, **measured(selected, "cpu_ms", "gpu_ms")))
                pair.append(folder)
            deltas.append(dict(scene=scene, run=n, ticks=len(frames), **compare(*pair, len(frames))))
            if n == 1:
                for mark in marks:
                    mae = difference(pair[0] / mark, pair[1] / mark)
                    pictures.append(dict(scene=scene, file=mark, rgb_mae=mae))
        print(scene, deltas[-1], flush=True)
    write(root / "timings.csv", times)
    write(root / "deltas.csv", deltas)
    write(root / "pictures.csv", pictures)


def soak(path, seconds):
    with path.open() as f:
        data = list(csv.DictReader(line for line in f if line.startswith("tick,") or line[:1].isdigit()))
    if len(data) != seconds * 60:
        raise ValueError(f"Incomplete trace in {path}: {len(data)} frames")
    last = -1.
    for i, row in enumerate(data):
        t = float(row["elapsed_s"])
        if int(row["tick"]) != i or not t > last or not float(row["gpu_ms"]) > 0 or not int(row["local_bytes"]):
            raise ValueError(f"Invalid sample at {i}")
        last = t
    if last < seconds - .1:
        raise ValueError("Trace ran faster than real time")
    return data


def endurance(root):
    hidden = (root / "hidden.txt").read_text()
    if "drift OK" not in hidden or hidden.count("frame,") != 22:
        raise ValueError("Incomplete window/input test")
    data = soak(root / "long.csv", 1800)
    summary, series = [], []
    for lap in range(6):
        part = data[lap * 18000:(lap + 1) * 18000]
        for scene in ["normal", *dict.fromkeys(r["scene"] for r in part)]:
            # Exclude only startup and the explicit size-change exercise from normal.
            chunk = [r for r in part if r["tick"] != "0" and
                     (r["scene"] != "resize" if scene == "normal" else r["scene"] == scene)]
            summary.append(dict(lap=lap + 1, scene=scene,
                                **measured(chunk, "work_ms", "gpu_ms", "cpu_ms", "submit_ms"),
                                peak_bytes=max(int(r["local_bytes"]) for r in chunk)))
        for i in range(0, len(part), 60):
            block = part[i:i+60]
            series.append(dict(second=lap * 300 + i // 60, scene=block[0]["scene"],
                               local_bytes=block[0]["local_bytes"], **measured(block, "work_ms", "gpu_ms")))
    write(root / "laps.csv", summary)
    write(root / "seconds.csv", series)
    changes = [r for a, r in zip(data, data[1:]) if (a["w"], a["h"]) != (r["w"], r["h"])]
    if len(changes) != 120:
        raise ValueError(f"Expected 120 resizes, got {len(changes)}")
    write(root / "resizes.csv", changes)
    for label, chunk in (("all", data), ("normal", [r for r in data[1:] if r["scene"] != "resize"]),
                         ("resize", changes)):
        print(label, measured(chunk, "work_ms", "gpu_ms"))
    print("Last frame start", data[-1]["elapsed_s"], "s, first frame", data[0]["work_ms"], "ms")


def timing_rows(path, data):
    # Use the names emitted by the renderer. DictReader alone would silently
    # discard a repeated column, particularly easy to miss for an empty bake.
    with path.open() as f:
        rows = csv.reader(line for line in f if line.startswith("passes,"))
        header = next(rows, [])
        if len(header) < 2 or not all(header) or len(set(header)) != len(header):
            raise ValueError("Missing or duplicate GPU stage label")
        passes = []
        for frame, row in zip(data, rows, strict=True):
            values = list(map(float, row[1:]))
            if (len(row) != len(header) or not all(math.isfinite(t) and t >= 0 for t in values)
                    or not abs(sum(values) - float(frame["gpu_ms"])) <= .001):
                raise ValueError(f"Timestamp mismatch at {frame['tick']}")
            passes.append(dict(zip(header[1:], values, strict=True)))
    return passes


def stages(root):
    path = root / "stages.csv"
    data = soak(path, 110)
    passes = timing_rows(path, data)
    totals = []
    for scene in dict.fromkeys(r["scene"] for r in data):
        indices = [i for i, r in enumerate(data) if i and r["scene"] == scene]
        averages = {k: round(statistics.mean(passes[i][k] for i in indices), 5) for k in passes[0]}
        totals.append(dict(scene=scene, n=len(indices), **averages))
    write(root / "breakdown.csv", totals)


if __name__ == "__main__":
    if sys.argv[1:] == ["--scenes"]:
        print(*SCENES)
        sys.exit()
    if sys.argv[1:] == ["--film-tape"]:
        tape = Path("scenes/shore-input/discovery.scene").read_text()
        commands = [line.partition("#")[0].strip() for line in tape.splitlines()]
        header, *actions = filter(None, commands)
        print(header)
        actions = [a for a in actions if a.split()[1:] != ["mark"]]
        actions.extend(f"{i} mark" for i in range(0, sum(map(int, header.split()[3:])), 2))
        print(*sorted(actions, key=lambda a: int(a.split()[0])), sep="\n")
        sys.exit()
    directory = Path(sys.argv[1])
    for test in sys.argv[2:] or ("endurance", "stages", "matched"):
        {"endurance": endurance, "matched": matched, "stages": stages}[test](directory)
