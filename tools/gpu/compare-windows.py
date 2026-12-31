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


def pixels(path, size=(1600, 1000)):
    data = subprocess.check_output(["ffmpeg", "-v", "error", "-i", str(path),
                                    "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
    if len(data) != size[0] * size[1] * 3:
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


def compare_poses(mac, win, camera, ids):
    # Compare visible components, not bit patterns of rig data computed
    # with different math libraries. Check all three pools throughout.
    def poses(folder):
        return (row for row in read(folder, "pose") if int(row["id"]) in ids)

    expected = ((str(i), str(j)) for i in range(len(camera)) for j in ids)
    delta = [0., 0.]
    for key, a, b in zip(expected, poses(mac), poses(win), strict=True):
        if any((p["tick"], p["id"]) != key for p in (a, b)):
            raise ValueError(f"Pose mismatch at {key}")
        for j, prefix in enumerate(("", "attitude_")):
            for axis in "xyz":
                diff = abs(float(a[prefix+axis]) - float(b[prefix+axis]))
                if not math.isfinite(diff) or diff > 1e-5:
                    raise ValueError(f"Pose mismatch at {key}: {prefix}{axis} {diff}")
                delta[j] = max(delta[j], diff)
    return delta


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
    delta = compare_poses(mac, win, camera, range(3))
    print(f"Swimmer 2 from tick {enter} to {leave-1}, resumed crouch; "
          f"max swimmer position delta {delta[0]:.6g} m, attitude delta {delta[1]:.6g}")
    for name in marks:
        layers = [(win / f"{name}.{layer}.png").read_bytes()
                  for layer in ("before", "water", "distance")]
        if len(set(layers)) != 3 or not all(layers):
            raise ValueError(f"Invalid inspection images at {name}")


def water_contacts(mac, win, tape, camera, marks, scene):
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
    if scene == "pad":
        start, end = pauses
        release = next(int(row[0]) for row in tape if row[1:] == ["release"])
        held = camera[start:end]
        if len({row["time"] for row in held}) != 1 or camera[end]["time"] == held[0]["time"]:
            raise ValueError("Pad replay failed to freeze or resume")
        if held[0]["forward_x"] == held[-1]["forward_x"]:
            raise ValueError("Could not turn while paused")
        if len({row["frame"] for row in camera[release:end]}) != 1:
            raise ValueError("Camera drift after pad release")
        print("Turned while paused, stationary after pad release")
    elif len(pauses) == 2 and int(next(row for row in tape if row)[1]) in (1, 12, 13, 15):
        # The same camera on either side of a time pause must see the
        # same water and bed, regardless of how many frames were submitted.
        start, end = pauses
        held = [name for name in marks if start <= int(name[:-4]) < end]
        if len(held) < 2 or len({(win / name).read_bytes() for name in held}) != 1:
            raise ValueError("Scene changed during pause or missing samples")
        if (win / marks[0]).read_bytes() == (win / held[0]).read_bytes():
            raise ValueError("No change before pause")
        print(f"Paused image identical at {held}")


def animals(mac, win, tape, camera, scene):
    # Slot 50 packs the first two Pikaia positions into the logged
    # center and attitude lanes. The third is in an unlogged lane.
    delta = compare_poses(mac, win, camera, range(11))
    prey_delta = compare_poses(mac, win, camera, (50,))
    contacts = read(win, "contact")
    for a, b in zip(read(mac, "contact"), contacts, strict=True):
        if a["escaping"] != b["escaping"] or a["prints"] != b["prints"]:
            raise ValueError(f"Escape or imprint mismatch at {a['tick']}")
    print(f"Max animal position delta {delta[0]:.6g} m, attitude delta {delta[1]:.6g}; "
          f"prey delta {max(prey_delta):.6g} m; escape states and imprint counts agree over {len(camera)} frames")
    if scene in ("trail", "tracks"):
        subject = 7
        events = {int(row[0]): row[1] for row in tape if row[1:] in (["next"], ["previous"])}
        for i, (selection, _) in enumerate(zip(read(win, "selection"), camera, strict=True)):
            subject += {"next": 1, "previous": -1}.get(events.get(i), 0)
            if selection["subject"] != f"crawler-{subject}" or not int(contacts[i]["prints"]):
                raise ValueError(f"Lost crawler or track history at {i}")
    elif scene == "escape":
        tap = next(i for i, c in enumerate(contacts) if c["tap_time"])
        escape = next(i for i, c in enumerate(contacts) if int(c["escaping"]) & 1)
        if escape - tap != 14:
            raise ValueError(f"Unexpected escape delay: {escape - tap}")
        print(f"Swimmer 1 escaped at {escape}, 14 ticks after tap")
    elif scene == "hunt":
        prey = [p for p in read(win, "pose") if p["id"] == "50"]
        visible = [any(float(p[k]) for k in "xyz") for p in prey]
        if visible != [i < 158 for i in range(len(camera))]:
            raise ValueError("Expected first Pikaia to be consumed at tick 158")


def lens_check(mac, win, scene):
    def frame(folder, tick):
        return pixels(folder / f"{tick:04d}.png", (2304, 1296))

    if scene == "optics":
        # A static sky. Each of the five controls must have an independent
        # visible effect, and toggling it back must restore the image.
        for folder in (mac, win):
            base = frame(folder, 21)
            variants = {(folder / f"{i:04d}.png").read_bytes() for i in range(21, 27)}
            if len(variants) != 6:
                raise ValueError(f"Missing optical effect in {folder}")
            for tick in (27, 35):
                restored = frame(folder, tick)
                if base != restored and sum(abs(x-y) for x, y in zip(base, restored)) > .01 * len(base):
                    raise ValueError(f"Effects failed to reset at {tick} in {folder}")
        print("Five independent effects, restored within 0.01 / 255 mean RGB error")
    elif scene == "exposure":
        for folder in (mac, win):
            means = []
            for tick in (60, 155, 365, 370, 405, 479):
                data = frame(folder, tick)
                means.append(sum(data) / len(data))
            a, b, c, d, e, f = means
            if not (a < b < c and c - a > 5 and d > e > f and d - f > 5):
                raise ValueError(f"Unexpected adaptation in {folder}: {means}")
            print(f"{folder.name}: mean RGB " + " ".join(f"{v:.2f}" for v in means))


def street(mac, win, full, scene="", morning=False):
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
    water_contacts(mac, win, tape, right, marks, scene)
    if any(row[1:] == ["swimmer"] for row in tape):
        discovery(mac, win, tape, right, marks)
    lens_check(mac, win, scene)
    if scene in ("trail", "tracks", "silt", "escape", "hunt"):
        animals(mac, win, tape, right, scene)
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
    if len(sys.argv) in (5, 6) and sys.argv[1] in ("--street", "--morning"):
        street(*map(Path, sys.argv[2:5]), *sys.argv[5:], morning=sys.argv[1] == "--morning")
    elif len(sys.argv) == 3:
        compare(Path(sys.argv[1]), Path(sys.argv[2]))
    else:
        sys.exit("usage: compare-windows.py [--street|--morning] METAL WINDOWS [REFERENCE [SCENE]]")
