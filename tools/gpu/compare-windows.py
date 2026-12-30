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


def compare(a, b):
    for file in ("input.scene", "selection.csv", "camera.csv"):
        if (a / file).read_text() != (b / file).read_text():
            raise ValueError(f"Replay mismatch: {file}")
    for folder in (a, b):
        device = (folder / "device.txt").read_text().strip()
        if not device.startswith("1600x1000 / MSAA 4 /"):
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
    compare(Path(sys.argv[1]), Path(sys.argv[2]))
