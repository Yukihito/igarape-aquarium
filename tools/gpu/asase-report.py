"""Compare two matched captures without modifying either experiment."""
import argparse
import json
import os
import runpy
import shutil
import subprocess
from pathlib import Path

results = runpy.run_path(str(Path(__file__).with_name("asase-results.py")))
SIDES = ("mac", "win")
PAIRS = (("mac", 0, 2), ("win", 1, 3), ("before", 0, 1), ("after", 2, 3))


def revisions(root, kind):
    paths = [root / f"{side}-{kind}" / "revision" for side in ("mac", "windows")]
    if not any(p.exists() for p in paths):
        return None  # Captures from the original port predate these manifests.
    first, second = [p.read_text() for p in paths]
    if first != second:
        raise ValueError(f"Mixed revisions in {root} ({kind})")
    return first


def film(root, dest):
    capture = revisions(root, "film-info")
    if revisions(root, "matched") != capture:
        raise ValueError("Film and measured scenes are from different revisions")
    left, right = [root / f"{side}-film" for side in SIDES]
    tape, frames, marks = results["sequence"](left)
    expected = root / "mac-film-info/film.scene" if capture else root / "film.scene"
    if results["sequence"](right)[0] != tape or tape != expected.read_text():
        raise ValueError("Film tapes differ")
    if marks != [f"{i:04}.png" for i in range(0, len(frames), 2)]:
        raise ValueError("Expected one mark every other tick")
    results["compare"](left, right, len(frames))
    for side, folder in zip(SIDES, (left, right)):
        results["compare"](folder, root / f"{side}1-discovery", len(frames))
    command = ["ffmpeg", "-v", "error", "-n"]
    for folder in (left, right):
        if sorted(p.name for p in folder.glob("*.png")) != marks:
            raise ValueError(f"Incomplete film in {folder}")
        listing = dest / (folder.name + ".txt")
        base = os.path.relpath(folder, dest).replace("'", "'\\''")
        listing.write_text("".join(f"file '{base}/{name}'\n" for name in marks))
        # Resolve all entries relative to the capture, even for paths containing spaces.
        command += ["-r", "30", "-f", "concat", "-safe", "0", "-i", str(listing)]
    command += ["-filter_complex", "[0:v]scale=1152:648:flags=lanczos[a];"
                "[1:v]scale=1152:648:flags=lanczos[b];[a][b]hstack[pair]"]
    for stream, name in [("[pair]", "side-by-side"), ("1:v", "windows")]:
        command += ["-map", stream]
        if stream == "1:v":
            command += ["-vf", "scale=1920:1080:flags=lanczos"]
        command += ["-pix_fmt", "yuv420p", "-c:v", "libx264", "-crf", "15",
                    "-preset", "fast", "-movflags", "+faststart", str(dest / (name + ".mp4"))]
    subprocess.run(command, check=True)


def report(roots, dest):
    devices, samples, motion, images = {}, [], [], []
    revisions_used = [revisions(root, "matched") for root in roots]
    for scene in results["SCENES"]:
        print(scene, flush=True)
        ref = None
        for run in range(1, 4):
            folders = [root / f"{side}{run}-{scene}" for root in roots for side in SIDES]
            for idx, folder in enumerate(folders):
                tape, frames, marks = results["sequence"](folder)
                if not marks or len(set(marks)) != len(marks):
                    raise ValueError(f"Missing or duplicate marks in {folder}")
                if ref is not None and tape != ref:
                    raise ValueError(f"Different tape in {folder}")
                ref = tape
                device = (folder / "device.txt").read_text().strip()
                if devices.setdefault(idx, device) != device:
                    raise ValueError(f"Device changed in {folder}")
                selected = [r for r in frames if r["warmup"] == "0"]
                samples.append(dict(scene=scene, slot=idx, run=run,
                                    **results["measured"](selected, "cpu_ms", "gpu_ms")))
            for label, i, j in PAIRS:
                delta = results["compare"](folders[i], folders[j], len(frames))
                if label in SIDES:
                    # Unlike cross-platform comparisons, keep bit-level changes
                    # in the remaining joints, feet and trails visible as well.
                    for name in ("camera", "pose", "contact", "selection", "animals"):
                        files = [folders[k] / (name + ".csv") for k in (i, j)]
                        if name == "animals" and delta["prey_coverage"] != "full":
                            delta["animals_identical"] = ""
                            continue
                        delta[name + "_identical"] = int(files[0].read_bytes() == files[1].read_bytes())
                else:
                    delta.update({n + "_identical": "" for n in ("camera", "pose", "contact", "selection", "animals")})
                motion.append(dict(scene=scene, run=run, pair=label, ticks=len(frames), **delta))
            if run == 1:
                for mark in marks:
                    files = [folder / mark for folder in folders]
                    values = {}
                    for key, i, j in PAIRS:
                        mean, peak, changed = results["image_delta"](files[i], files[j])
                        values.update({key: mean, key + "_max": peak, key + "_channels": changed})
                    for idx, path in enumerate(files):
                        shutil.copyfile(path, dest / f"{scene}-{idx}-{mark}")
                    images.append(dict(scene=scene, file=mark, **values))
    for name, rows in [("times", samples), ("motion", motion), ("images", images)]:
        results["write"](dest / (name + ".csv"), rows)
    data = dict(names=[r.name for r in roots], revisions=revisions_used, devices=list(devices.values()),
                samples=samples, motion=motion, images=images, extra=[])
    for idx, root in enumerate(roots):
        extra = {}
        for name in ("laps", "breakdown", "seconds", "resizes"):
            path = root / (name + ".csv")
            if path.exists():
                shutil.copyfile(path, dest / f"{idx}-{name}.csv")
                extra[name] = list(results["rows"](path)) if name in ("laps", "breakdown") else True
        data["extra"].append(extra)
    template = Path(__file__).with_name("asase-report.html").read_text()
    payload = json.dumps(data, ensure_ascii=False, allow_nan=False).replace("<", "\\u003c")
    player = '<h2>B　Mac ／ Windows</h2><video controls src="side-by-side.mp4"></video>' if (dest / "side-by-side.mp4").exists() else ""
    (dest / "index.html").write_text(template.replace("@FILM@", player).replace("@DATA@", payload))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("before", type=Path)
    parser.add_argument("after", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--film", action="store_true", help="encode the after capture's 30 fps replay")
    args = parser.parse_args()
    args.output.mkdir(parents=True)
    if args.film:
        film(args.after, args.output)
    report([args.before, args.after], args.output)
