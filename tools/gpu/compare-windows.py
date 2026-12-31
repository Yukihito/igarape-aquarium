"""Compare two --observe directories without third-party Python packages."""
import csv
import math
import statistics
import subprocess
import sys
from pathlib import Path


def read(folder, name):
    with (folder / (name + ".csv")).open() as f:
        return list(csv.DictReader(f))


def pixels(path):
    data = subprocess.check_output(["ffmpeg", "-v", "error", "-i", str(path),
                                    "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
    if len(data) != 1600 * 1000 * 3:
        raise ValueError(f"Unexpected resolution: {path}")
    return data


def timings(folders, format_prefix):
    for folder in folders:
        device = (folder / "device.txt").read_text().strip()
        if not device.startswith(format_prefix):
            raise ValueError(device)
        rows = read(folder, "frames")
        if len(rows) != len(read(folder, "camera")):
            raise ValueError("Missing GPU samples")
        times = sorted(float(r["gpu_ms"]) for r in rows if r["warmup"] == "0")
        if not times or not all(t > 0 and math.isfinite(t) for t in times):
            raise ValueError("Invalid GPU timestamps")
        print(device)
        print(f"{len(times)} frames, GPU median {statistics.median(times):.4f} ms, "
              f"p95 {times[math.ceil(.95 * len(times)) - 1]:.4f} ms")


def discovery(mac, win, tape, camera, marks):
    enter, = (int(row[0]) for row in tape if row[1:] == ["swimmer"])
    leave, = (int(row[0]) for row in tape if row[1:] == ["walk"])
    for i, (view, selection) in enumerate(zip(camera, read(win, "selection"), strict=True)):
        want = ("orbit", "swimmer-2") if enter <= i < leave else ("walk", "")
        if (selection["mode"], selection["subject"]) != want or selection["tick"] != view["tick"]:
            raise ValueError(f"Unexpected inspection at {i}")
    for axis in ("x", "y", "z", "forward_x", "forward_y", "forward_z"):
        if abs(float(camera[-1][axis]) - float(camera[enter-1][axis])) > .003:
            raise ValueError(f"Failed to resume crouched view: {axis}")
    # Compare visible components, not bit patterns of rig data computed
    # with different math libraries. Check all three pools throughout.
    def swimmers(folder):
        return (row for row in read(folder, "pose") if int(row["id"]) < 3)

    expected = ((str(i), str(j)) for i in range(len(camera)) for j in range(3))
    delta = [0., 0.]
    for key, a, b in zip(expected, swimmers(mac), swimmers(win), strict=True):
        if any((p["tick"], p["id"]) != key for p in (a, b)):
            raise ValueError(f"Pose mismatch at {key}")
        for j, prefix in enumerate(("", "attitude_")):
            for axis in "xyz":
                diff = abs(float(a[prefix+axis]) - float(b[prefix+axis]))
                if not math.isfinite(diff) or diff > 1e-5:
                    raise ValueError(f"Swimmer mismatch at {key}: {prefix}{axis} {diff}")
                delta[j] = max(delta[j], diff)
    print(f"Swimmer 2 from tick {enter} to {leave-1}, resumed crouch; "
          f"max swimmer position delta {delta[0]:.6g} m, attitude delta {delta[1]:.6g}")
    for name in marks:
        layers = [(win / f"{name}.{layer}.png").read_bytes()
                  for layer in ("before", "water", "distance")]
        if len(set(layers)) != 3 or not all(layers):
            raise ValueError(f"Invalid inspection images at {name}")


def water_contacts(mac, win, tape, camera, marks):
    # Contact times/positions are shared Rust inputs to the water shader.
    # Do not require identical pose hashes across ARM and x86.
    touch, previous = [], ""
    wet = 0
    for i, (a, b, _) in enumerate(zip(read(mac, "contact"), read(win, "contact"), camera, strict=True)):
        if any(a[key] != b[key] for key in ("tick", "tap_time", "steps")):
            raise ValueError(f"Water contact mismatch at {i}")
        wet += int(b["steps"]) > 0
        if b["tap_time"] != previous:
            touch.append(i)
            previous = b["tap_time"]
            for key in ("tap_x", "tap_z"):
                if not abs(float(a[key]) - float(b[key])) <= 1e-5:
                    raise ValueError(f"Tap position mismatch at {i}")
    print(f"Water taps at {touch}, {wet} frames with active footsteps")
    pauses = [int(row[0]) for row in tape if row[1:] == ["pause"]]
    if len(pauses) == 2 and int(next(row for row in tape if row)[1]) == 15:
        # The same camera on either side of a time pause must see the
        # same gust, regardless of how many frames were submitted.
        start, end = pauses
        held = [name for name in marks if start <= int(name[:-4]) < end]
        if len(held) < 2 or len({(win / name).read_bytes() for name in held}) != 1:
            raise ValueError("Reflection changed during pause or missing samples")
        if (win / marks[0]).read_bytes() == (win / held[0]).read_bytes():
            raise ValueError("No change from still water to gust")
        print(f"Paused reflection identical at {held}")


def street(mac, win, full, morning=False):
    # Compare camera motion across CPUs. Only compare images on
    # the same GPU, varying one optimization at a time.
    for file in ("input.scene", "selection.csv"):
        if any((mac / file).read_text() != (p / file).read_text() for p in (win, full)):
            raise ValueError(f"Replay mismatch: {file}")
    tape = [line.partition("#")[0].split() for line in (mac / "input.scene").read_text().splitlines()]
    header = next(row for row in tape if row)
    count = int(header[3]) + int(header[4])
    left, right = read(mac, "camera"), read(win, "camera")
    if len(left) != count or right != read(full, "camera"):
        raise ValueError("Missing frames or inconsistent Windows replay")
    delta = [0., 0.]
    for i, (a, b) in enumerate(zip(left, right, strict=True)):
        if a["tick"] != str(i) or b["tick"] != str(i) or a["time"] != b["time"]:
            raise ValueError(f"Timeline mismatch at {i}")
        for j, prefix in enumerate(("", "forward_")):
            for axis in "xyz":
                name = prefix + axis
                diff = abs(float(a[name]) - float(b[name]))
                if not math.isfinite(diff) or diff > 1e-5:
                    raise ValueError(f"Camera mismatch at {i}: {name} {diff}")
                delta[j] = max(delta[j], diff)
    print(f"{count} frames, max position delta {delta[0]:.6g} m, direction delta {delta[1]:.6g}")
    marks = [f"{int(row[0]):04d}.png" for row in tape if row[1:] == ["mark"]]
    if not marks:
        raise ValueError("No marked frames")
    feature = "road reuse" if morning else "culling"
    if morning:
        cached = {f"{int(row['tick']):04d}.png" for row in read(win, "frames")
                  if row["road_reused"] == "1"}
        if not cached.intersection(marks) or not set(marks).difference(cached):
            raise ValueError("Need both cached and live road pictures")
        if any(row["road_reused"] != "0" for row in read(full, "frames")):
            raise ValueError("Reference must draw the road every frame")
        print(f"{len(cached)} frames reused pavement, including {len(cached.intersection(marks))} marks")
    for name in marks:
        if not (mac / name).is_file() or (win / name).read_bytes() != (full / name).read_bytes():
            raise ValueError(f"Missing reference or {feature} mismatch: {name}")
    print(f"{len(marks)} identical Windows pictures with {feature} enabled and disabled")
    water_contacts(mac, win, tape, right, marks)
    if any(row[1:] == ["swimmer"] for row in tape):
        discovery(mac, win, tape, right, marks)
    timings((mac, win, full), "2304x1296 / MSAA 2 /")


def compare(a, b):
    for file in ("input.scene", "selection.csv", "camera.csv"):
        if (a / file).read_text() != (b / file).read_text():
            raise ValueError(f"Replay mismatch: {file}")
    timings((a, b), "1600x1000 / MSAA 4 /")
    # Rust's math functions can round differently on arm64 and x86_64.
    # Report that separately from the six visible lanes of each pose.
    changes, delta = 0, 0
    for x, y in zip(read(a, "pose"), read(b, "pose"), strict=True):
        if (x["tick"], x["id"]) != (y["tick"], y["id"]):
            raise ValueError("Pose order mismatch")
        changes += (x["pose"], x["rig"]) != (y["pose"], y["rig"])
        for key in ("x", "y", "z", "attitude_x", "attitude_y", "attitude_z"):
            delta = max(delta, abs(float(x[key]) - float(y[key])))
    print(f"Changed pose fingerprints: {changes}, max logged component delta {delta:.6g}")
    for row in (a / "input.scene").read_text().splitlines():
        tokens = row.partition("#")[0].split()
        if tokens[1:] != ["mark"]:
            continue
        name = f"{int(tokens[0]):04d}.png"
        left, right = pixels(a / name), pixels(b / name)
        error = sum(abs(x-y) for x, y in zip(left, right))
        print(f"{name} mean absolute RGB difference {error/len(left):.4f} / 255")


if __name__ == "__main__":
    if len(sys.argv) == 5 and sys.argv[1] in ("--street", "--morning"):
        street(*map(Path, sys.argv[2:]), morning=sys.argv[1] == "--morning")
    elif len(sys.argv) == 3:
        compare(Path(sys.argv[1]), Path(sys.argv[2]))
    else:
        sys.exit("usage: compare-windows.py [--street|--morning] METAL WINDOWS [REFERENCE]")
