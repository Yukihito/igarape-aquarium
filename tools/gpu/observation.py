"""Shared acquisition and validation for 4K observation experiments."""
import csv
import json
import math
from pathlib import Path
import runpy
import shutil
import statistics
import subprocess

transfer = runpy.run_path(str(Path(__file__).resolve().parents[1] / "gallery/transfer.py"))
TRACES = ("camera.csv", "pose.csv", "animals.csv", "effects.csv", "selection.csv", "contact.csv")


def require(condition, message):
    if not condition:
        raise ValueError(message)


def retrieve(root, prefix, trial, names, get, reuse=None):
    """Inventory logs on Windows and only retrieve the requested content."""
    manifest = root / f"files-{trial}.json"
    if not manifest.exists():
        info = transfer["inventory"]([prefix + n for n in names])
        data = dict(zip(names, info, strict=True))
        manifest.with_suffix(".tmp").write_text(json.dumps(data, indent=2))
        manifest.with_suffix(".tmp").rename(manifest)
    data = json.loads(manifest.read_text())
    require(set(data) == set(names), "incomplete file list")
    pending = {}
    for name in get:
        dst = root / name
        item = data[name]
        require(item["windows"] == prefix + name, "wrong job")
        if reuse and not dst.exists():
            short = root / reuse(name)
            if short.exists() and name.endswith("wire.bgra"):
                part = root / (item["sha256"] + ".part")
                if not part.exists():
                    shutil.copyfile(short, part)
            elif short.exists() and transfer["digest"](short) == item["sha256"]:
                dst.parent.mkdir(exist_ok=True)
                dst.hardlink_to(short)
        if dst.exists():
            transfer["check"](dst, item)
        else:
            pending.setdefault(item["sha256"], []).append(dst)
    if pending:
        files = [(prefix + n, data[n]) for n in get if not (root / n).exists()]
        transfer["download"](root, files)
        for digest, paths in pending.items():
            part = root / (digest + ".part")
            for dst in paths:
                dst.parent.mkdir(exist_ok=True)
                dst.hardlink_to(part)
            part.unlink()


def stats(values):
    ordered = sorted(values)
    return [round(statistics.median(ordered), 5), round(ordered[math.ceil(.95*len(ordered))-1], 5)]


def write_csv(path, rows):
    with path.open("w", newline="") as f:
        writer = csv.DictWriter(f, fieldnames=list(rows[0]))
        writer.writeheader()
        writer.writerows(rows)


def ffmpeg(*args):
    return subprocess.check_output(["ffmpeg", "-nostdin", "-v", "error", "-y", *args])


def restore_files(base, dest, keys):
    """Restore the published comparison without a Windows PC or raw video."""
    gallery = runpy.run_path(str(Path(__file__).resolve().parents[1] / "gallery/gallery.py"))
    for key in keys:
        entry = gallery["read"](key)
        for item in entry["files"]:
            rel = Path(item["local"]).relative_to(base)
            output = gallery["safe"](dest, rel)
            if output.exists():
                transfer["check"](output, item)
            else:
                gallery["publish"](gallery["source"](item, "das"), output, item)
