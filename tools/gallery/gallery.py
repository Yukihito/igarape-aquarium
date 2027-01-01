"""Mac's offline experiment index. Run via tools/gallery.sh from this checkout."""
import argparse
import csv
from datetime import datetime, timezone
import gzip
import hashlib
import json
import math
import os
from pathlib import Path
import re
import runpy
import shutil
import statistics
import subprocess
import sys
import tempfile
import tomllib
from urllib.parse import quote

TOOLS = Path(__file__).resolve().parent
transfer = runpy.run_path(str(TOOLS / "transfer.py"))
digest, check = transfer["digest"], transfer["check"]
HOME = Path("Gallery")
DB = HOME / "records"
MEDIA = HOME / "media"
DAS = Path("/Volumes/yukihitoho_das")
LEGACY = Path("legacy/2027-01-01")
SEAL = "718ef8e42cf92772e4763d1e97239d7a6c6fe1c4ac907ac3a829db9425618c62"
SOURCE = "33723cca3b33fb0cb57028fe5e46359f981d8b0793212ff073f29d9b3b8d958d"
GROUPS = {"水槽": "01-aquarium", "浅瀬": "02-asase", "標本室": "03-windows-port", "GPU": "04-gpu-experiments"}
IMAGES = (".png", ".jpg", ".jpeg")


def safe(base, name):
    path = Path(name)
    if not path.parts or path.is_absolute() or ".." in path.parts:
        raise ValueError(f"相対パスが必要です {name}")
    for part in path.parts:
        base = base / part
        if base.is_symlink():
            raise ValueError(f"リンクは使用できません {base}")
    return base


def volume():
    if DAS.is_symlink() or not DAS.is_mount():
        raise ValueError("DAS 未接続。Mac の記録は保存待ちのままです")
    root = safe(DAS, "Igarape")
    if digest(safe(root, LEGACY / "records/SHA256SUMS")) != SEAL:
        raise ValueError("DAS の保全記録が一致しません")
    return root


def identifier(name):
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,99}", name):
        raise ValueError("ID は英数字、-、_ で指定してください")
    return name


def write(path, data):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        tmp.write(data.encode())
    os.replace(tmp.name, path)


def encode(obj):
    return json.dumps(obj, ensure_ascii=False, indent=2) + "\n"


def record_path(key):
    return safe(DB, identifier(key) + ".json")


def read(key):
    entry = json.loads(record_path(key).read_text())
    if entry["id"] != key or any(not re.fullmatch("[0-9a-f]{64}", f["sha256"]) for f in entry["files"]):
        raise ValueError(f"索引の ID または SHA-256 が不正です {key}")
    return entry


def save(record):
    write(record_path(record["id"]), encode(record))


def build():
    entries = sorted((read(p.stem) for p in DB.glob("*.json")), key=lambda e: e["date"], reverse=True)
    for entry in entries:
        if entry.get("report"):
            report = safe(Path.cwd(), entry.pop("report"))
            if report.suffix == ".html" and report.is_file():
                entry["reportUrl"] = "../" + quote(str(report.relative_to(Path.cwd())))
        for i, item in enumerate(entry["files"], 1):
            path = restored(entry, i, item)
            if path.is_file():
                item["restored"] = quote(str(path.relative_to(HOME)))
    html = (TOOLS / "index.html").read_text().replace("__INDEX__", encode(entries).replace("<", r"\u003c"))
    write(HOME / "index.html", html)
    print(f"{len(entries)} 件  {(HOME / 'index.html').resolve()}")


def preview(src, item, start=0, still=False):
    movie = src.suffix.lower() == ".mp4"
    stem = item["sha256"] + (f"-{int(start*1000)}" if movie else "")
    for video in ([False, True] if movie and not still else [False]):
        name = stem + (".mp4" if video else ".jpg")
        output = safe(MEDIA, name)
        if not output.exists():
            with tempfile.TemporaryDirectory(dir=MEDIA) as tmp:
                command = ["ffmpeg", "-nostdin", "-loglevel", "error"]
                if movie:
                    command += ["-ss", str(start)]
                command += ["-i", str(src.resolve()), "-an", "-map_metadata", "-1"]
                if video:
                    command += ["-t", "7", "-vf", "fps=24,scale='min(iw,960)':-2",
                                "-c:v", "libx264", "-crf", "23", "-pix_fmt", "yuv420p", "-movflags", "+faststart"]
                else:
                    command += ["-frames:v", "1", "-vf", "scale='min(iw,1600)':-2", "-q:v", "2"]
                temp = Path(tmp) / name
                subprocess.run(command + [str(temp)], check=True)
                if not temp.stat().st_size:
                    raise ValueError("プレビューが空です")
                temp.rename(output)
        item["clip" if video else "image"] = "media/" + name


def register(entry, paths):
    key = identifier(entry["id"])
    if record_path(key).exists():
        raise ValueError(f"登録済み {key}")
    if not 1 <= len(entry["labels"]) <= 2 or len(entry["labels"]) > len(paths):
        raise ValueError("見本は画像1〜2枚または映像1〜2本です")
    for i, (src, item) in enumerate(zip(paths, entry["files"], strict=True)):
        if i < len(entry["labels"]):
            if src.suffix.lower() not in (*IMAGES, ".mp4"):
                raise ValueError(f"未対応の見本 {src}")
            preview(src, item, entry.get("start", 0), len(entry["labels"]) > 1)
    if not entry.get("date"):
        entry["date"] = datetime.fromtimestamp(paths[0].stat().st_mtime, timezone.utc).astimezone().isoformat()
    save(entry)
    print(key, entry["title"], flush=True)


def catalog():
    root = volume()
    entries = tomllib.loads((TOOLS / "collection.toml").read_text())["entry"]
    manifest = safe(root, LEGACY / "records/source.jsonl.gz")
    if digest(manifest) != SOURCE:
        raise ValueError("保全台帳が一致しません")
    wanted = {name for e in entries for name in e["paths"]}
    originals = {}
    with gzip.open(manifest) as stream:
        for line in stream:
            row = json.loads(line)
            if row["path"] in wanted and row["kind"] == "file":
                originals[row["path"]] = row
    for entry in entries:
        if record_path(entry["id"]).exists():
            continue
        paths = []
        entry["files"] = []
        for name in entry.pop("paths"):
            src = safe(root, LEGACY / name)
            row = originals[name]
            item = dict(name=src.name, das=str(LEGACY / name), size=row["size"], sha256=row["sha256"])
            check(src, item)
            if name.startswith("project/target/"):
                rel = name.removeprefix("project/")
                local = safe(Path.cwd(), rel)
                if local.is_file() and local.stat().st_size == item["size"] and digest(local) == item["sha256"]:
                    item["local"] = rel
            paths.append(src)
            entry["files"].append(item)
        register(entry, paths)


def describe(args, count):
    labels = args.labels or (["記録"] if count == 1 else ["変更前", "変更後"])
    if len(labels) != count:
        raise ValueError("見本とラベルの数が一致しません")
    return dict(id=identifier(args.id), title=args.title, group=args.group, labels=labels,
                note=args.note, decision=args.decision, settings=args.settings, command=args.command,
                revision=args.revision, date=datetime.now().astimezone().isoformat(), files=[])


def add(args):
    entry = describe(args, len(args.paths))
    if args.report:
        report = safe(Path.cwd(), args.report)
        if report.suffix != ".html" or not report.is_file():
            raise ValueError("比較レポートの HTML が見つかりません")
        entry["report"] = args.report
    paths = [safe(Path.cwd(), n) for n in args.paths + args.attach]
    entry["start"] = args.start
    for src in paths:
        if not src.is_file() or src.suffix.lower() not in (*IMAGES, ".mp4", ".csv", ".txt", ".json", ".scene", ".uv"):
            raise ValueError(f"対応していないファイルです {src}")
        entry["files"].append(dict(name=src.name, local=str(src.relative_to(Path.cwd())),
                                   size=src.stat().st_size, sha256=digest(src)))
    register(entry, paths)


def publish(src, dst, item):
    if dst.exists():
        check(dst, item)
        return
    if dst.is_relative_to(DAS):
        # Never recursively create a missing mount point on the internal drive.
        base = volume()
        for part in dst.parent.relative_to(base).parts:
            base = safe(base, part)
            base.mkdir(exist_ok=True)
    else:
        dst.parent.mkdir(parents=True, exist_ok=True)
    transfer["space"](dst.parent, item["size"])
    with tempfile.TemporaryDirectory(dir=dst.parent) as tmp:
        temp = Path(tmp) / "copy"
        shutil.copyfile(src, temp)
        check(temp, item)
        os.link(temp, dst)


def windows(args):
    name = identifier(args.run)
    scene = identifier(args.scene)
    meta = safe(Path("target/windows-link"), f"Asase7-{name}/windows-matched")
    job = (meta / "job").read_text().strip()
    if job not in [f"D:/Igarape/experiments/Asase7-{name}-{mode}" for mode in ("full", "matched")]:
        raise ValueError("D の計測記録と一致しません")
    shots = args.shots
    if (len(shots) not in (1, 2) or len(set(shots)) != len(shots)
            or any(not re.fullmatch("[0-9]{4}", s) for s in shots)):
        raise ValueError("シーンの mark を4桁で1〜2件指定してください")
    if not args.labels:
        args.labels = [f"Frame {s}" for s in shots]
    entry = describe(args, len(shots))
    entry["revision"] = (meta / "revision").read_text().splitlines()[0]
    entry["date"] = datetime.fromtimestamp((meta / "job").stat().st_mtime).astimezone().isoformat()
    names = [s + ".png" for s in shots] + ["frames.csv", "device.txt", "input.scene"]
    prefix = job.removeprefix("D:/Igarape/") + "/win1-" + scene + "/"
    files = transfer["inventory"]([prefix + n for n in names])
    cache = safe(HOME, "selected/" + entry["id"])
    cache.mkdir(parents=True, exist_ok=True)
    missing = []
    for n, item in zip(names, files):
        path = safe(cache, n)
        if path.exists():
            check(path, item)
        else:
            missing.append((item["windows"], item))
    if missing:
        transfer["download"](cache, missing)
    paths = []
    for n, item in zip(names, files):
        path = safe(cache, n)
        part = cache / (item["sha256"] + ".part")
        if path.exists():
            check(path, item)
        else:
            part.rename(path)
        item.update(name=n, local=str(path))
        paths.append(path)
    entry["files"] = files
    with paths[-3].open() as stream:
        times = sorted(float(r["gpu_ms"]) for r in csv.DictReader(stream) if r["warmup"] == "0")
    if not times or not all(math.isfinite(t) and t > 0 for t in times):
        raise ValueError("GPU 計測値に欠損があります")
    entry["settings"] = paths[-2].read_text().strip() + " " + args.settings
    entry["metric"] = (f"GPU 中央値 {statistics.median(times):.2f} ms　P95 {times[(95*len(times)-1)//100]:.2f} ms"
                       f"　初回 {len(times)} フレーム")
    entry["command"] = args.command or f"tools/gpu/measure-asase.sh windows {name}-replay {job.split('-')[-1]}  # {scene}"
    entry["run"] = dict(job=job, scene=scene, marks=shots, revision=(meta / "revision").read_text().strip())
    register(entry, paths)
    print(f"{sum(item['size'] for item in files):,} bytes")


def source(item, mode):
    if mode in ("auto", "mac") and "local" in item:
        src = safe(Path.cwd(), item["local"])
        if src.exists():
            check(src, item)
            return src
    if mode in ("auto", "das") and "das" in item and DAS.is_mount():
        src = safe(volume(), item["das"])
        check(src, item)
        return src
    if mode in ("auto", "windows") and "windows" in item:
        incoming = safe(HOME, "incoming")
        incoming.mkdir(exist_ok=True)
        transfer["download"](incoming, [(item.get("backup", item["windows"]), item)])
        return incoming / (item["sha256"] + ".part")
    raise ValueError(f"原本のある保存先を接続してください {item['name']}")


def restored(entry, i, item):
    return safe(HOME, f"originals/{identifier(entry['id'])}/{i:02}-{Path(item['name']).name}")


def restore(args):
    entry = read(args.id)
    for i, item in enumerate(entry["files"], 1):
        dest = restored(entry, i, item)
        if dest.exists():
            check(dest, item)
        else:
            src = source(item, args.source)
            publish(src, dest, item)
            if src.parent == HOME / "incoming":
                src.unlink()
        print(dest)


def sync():
    volume()
    for path in sorted(DB.glob("*.json")):
        entry = read(path.stem)
        if all("das" in f for f in entry["files"]):
            continue
        folder = Path(GROUPS[entry["group"]]) / entry["id"]
        for i, item in enumerate(entry["files"], 1):
            name = folder / f"{i:02}-{Path(item['name']).name}"
            src = source(item, "mac")
            publish(src, safe(volume(), name), item)
            item["das"] = str(name)
        immutable(safe(volume(), folder / "record.json"), encode(entry))
        save(entry)
        print("DAS", folder)
    # One portable, immutable list. Recreate the previews from verified originals.
    data = encode([read(p.stem) for p in sorted(DB.glob("*.json"))])
    seal = hashlib.sha256(data.encode()).hexdigest()
    immutable(safe(volume(), f"gallery/{seal}.json"), data)
    print("索引 SHA-256", seal)


def immutable(path, data):
    with tempfile.TemporaryDirectory(dir=HOME) as tmp:
        src = Path(tmp) / "record"
        src.write_text(data)
        publish(src, path, dict(sha256=digest(src), size=src.stat().st_size))


def recover(seal):
    if not re.fullmatch("[a-f0-9]{64}", seal):
        raise ValueError("索引の SHA-256 を指定してください")
    path = safe(volume(), f"gallery/{seal}.json")
    if digest(path) != seal:
        raise ValueError("索引が一致しません")
    for entry in json.loads(path.read_text()):
        dest = record_path(entry["id"])
        if dest.exists() and read(entry["id"]) != entry:
            raise ValueError(f"異なる記録があります {dest}")
        for i, item in enumerate(entry["files"]):
            if i < len(entry["labels"]):
                preview(source(item, "das"), item, entry.get("start", 0), len(entry["labels"]) > 1)
        save(entry)


def preserve(args):
    for key in args.ids:
        entry = read(key)
        for item in entry["files"]:
            if "backup" not in item and not item.get("windows", "").startswith("preserved/"):
                item["backup" if "windows" in item else "windows"] = transfer["preserve"](source(item, "das"), item)
                save(entry)
        print("保存済み", key, flush=True)


def main():
    parser = argparse.ArgumentParser(description="観察記録の保存・比較・回収")
    commands = parser.add_subparsers(dest="action")
    for name in ("build", "catalog", "sync"):
        commands.add_parser(name)
    p = commands.add_parser("restore")
    p.add_argument("id")
    p.add_argument("--source", choices=["auto", "mac", "das", "windows"], default="auto")
    commands.add_parser("preserve").add_argument("ids", nargs="+")
    commands.add_parser("recover").add_argument("seal")
    for name in ("windows", "add"):
        p = commands.add_parser(name)
        p.add_argument("id")
        p.add_argument("--title", required=True)
        p.add_argument("--note", required=True)
        p.add_argument("--decision", default="観察中")
        p.add_argument("--settings", default="")
        p.add_argument("--command", default="")
        p.add_argument("--revision", default="")
        p.add_argument("--group", choices=GROUPS, default="GPU")
        p.add_argument("--labels", nargs="+")
        if name == "windows":
            p.add_argument("run")
            p.add_argument("scene")
            p.add_argument("shots", nargs="+")
        else:
            p.add_argument("paths", nargs="+")
            p.add_argument("--attach", nargs="+", default=[])
            p.add_argument("--report", help="プロジェクト内の比較用 HTML へのリンク")
            p.add_argument("--start", type=float, default=0)
    args = parser.parse_args()
    for folder in (HOME, DB, MEDIA):
        safe(Path.cwd(), folder).mkdir(exist_ok=True)
    if args.action in ("windows", "add") and record_path(args.id).exists():
        raise ValueError("登録済みです。新しい ID を指定してください")
    try:
        if args.action == "catalog":
            catalog()
        elif args.action == "add":
            add(args)
        elif args.action == "windows":
            windows(args)
        elif args.action == "restore":
            return restore(args)
        elif args.action == "sync":
            sync()
        elif args.action == "preserve":
            preserve(args)
        elif args.action == "recover":
            recover(args.seal)
        if args.action in ("add", "windows", "preserve"):
            if DAS.is_mount():
                sync()
            else:
                print("DAS 保存待ち。接続後に tools/gallery.sh sync を実行してください")
    finally:
        build()


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, KeyError, subprocess.CalledProcessError) as exc:
        sys.exit(f"gallery: {exc}")
