"""Film both builds on Metal, then align observed position and heading with the frames."""
import argparse
import csv
import json
import math
from pathlib import Path
import statistics
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
from observation import ffmpeg, require, restore_files

ROOT = Path("target/return20")
CASES = {"turn": (0.8, 420, "140 132", "-0.17"), "launch": (18.25, 300, "213 78", "-0.24")}
VERSIONS = {"old": ROOT/"before", "new": Path("target/release/asase")}
ORDER = ("before1", "after1", "after2", "before2", "before3", "after3")
KEY = "swim-return20"


def capture(version):
    ROOT.mkdir(parents=True, exist_ok=True)
    for key, (start, count, look, zoom) in CASES.items():
        scene = ROOT/(key+".scene")
        scene.write_text(f"asase 1 {start} 12 {count}\n0 look {look}\n0 zoom {zoom}\n"
                         + "".join(f"{i} mark\n" for i in range(12, 12+count, 2)))
        subprocess.run([VERSIONS[version], "--observe", scene, ROOT/f"{version}-{key}"], check=True)


def benchmark():
    scene = ROOT/"perf.scene"
    scene.write_text("asase 1 0.8 30 420\n0 look 140 132\n0 zoom -0.17\n218 mark\n")
    for key in ORDER:
        app = VERSIONS["old" if key.startswith("before") else "new"]
        subprocess.run([app, "--observe", scene, ROOT/key], check=True)


def film(key):
    with tempfile.TemporaryDirectory(dir=ROOT) as tmp:
        encode(key, Path(tmp))


def encode(key, tmp):
    args = []
    for version in VERSIONS:
        src = ROOT/f"{version}-{key}"
        require(sorted(src.glob("[0-9][0-9][0-9][0-9].png")) ==
                [src/f"{i:04}.png" for i in range(12,12+CASES[key][1],2)], "missing frame")
        for j,i in enumerate(range(12,12+CASES[key][1],2)):
            (tmp/f"{version}{j:04}.png").hardlink_to(src/f"{i:04}.png")
        args.extend(["-framerate", "30", "-i", tmp/(version+"%04d.png")])
    ffmpeg(*args, "-filter_complex",
           "[0:v]scale=1152:648:flags=lanczos[a];[1:v]scale=1152:648:flags=lanczos[b];[a][b]hstack",
           "-an", "-c:v", "libx264", "-preset", "fast", "-crf", "16", "-pix_fmt", "yuv420p",
           "-movflags", "+faststart", ROOT/(key+".mp4"))
    ffmpeg("-ss", "3.8" if key=="turn" else "1.8", "-i", ROOT/(key+".mp4"),
           "-frames:v", "1", ROOT/(key+".png"))


def rows(file):
    with file.open() as stream:
        return list(csv.DictReader(stream))


def track(root, key, version):
    d = root/f"{version}-{key}"
    start, count, *_ = CASES[key]
    animal = [r for r in rows(d/"animals.csv") if r["subject"]=="swimmer-1"]
    camera = rows(d/"camera.csv")
    require(len(animal)==len(camera)==count+12, "duration")
    points = []
    for i, (r,c) in enumerate(zip(animal,camera,strict=True)):
        require(int(c["tick"])==int(r["tick"])==i and abs(float(c["time"])-start-i/60)<.001,
                "time alignment")
        xyz = [float(r[k]) for k in ("x","y","z","forward_x","forward_z")]
        require(all(math.isfinite(v) for v in xyz), "pose")
        points.append(xyz)
    result = []
    for i in range(12,count+12,2):
        a,b = points[i-1],points[i+1]
        speed = math.hypot(b[0]-a[0],b[2]-a[2])*3000
        turn = 30*math.degrees(math.atan2(a[3]*b[4]-a[4]*b[3],a[3]*b[3]+a[4]*b[4]))
        result.append([speed,turn,100*(points[i][1]-points[12][1])])
    return result


def page(root):
    data = {}
    for key in CASES:
        tracks = [track(root,key,v) for v in VERSIONS]
        data[key] = dict(start=CASES[key][0]+.2,tracks=tracks)
    bench = {}
    for version in ("before","after"):
        series = []
        for key in ORDER:
            if key.startswith(version):
                r = [s for s in rows(root/key/"frames.csv") if s["warmup"]=="0"]
                require(len(r)==420, "incomplete benchmark")
                series.append(r)
        bench[version] = [statistics.median(float(s[k]) for r in series for s in r)
                          for k in ("cpu_ms","gpu_ms")]
    content = json.dumps(dict(clips=data,bench=bench),allow_nan=False)
    html = (HERE/"swim-return.html").read_text().replace("__DATA__",content)
    (root/"index.html").write_text(html)
    print(bench)


def publish():
    other = [ROOT/(k+".png") for k in CASES] + [ROOT/"perf.scene"]
    for k in CASES:
        for v in VERSIONS:
            d = ROOT/f"{v}-{k}"
            other.extend(d/n for n in ("input.scene","animals.csv","camera.csv","frames.csv","device.txt"))
    other.extend(ROOT/k/"frames.csv" for k in ORDER)
    revision = subprocess.check_output(["git","rev-parse","--short","HEAD"],text=True).strip()
    subprocess.run(["tools/gallery.sh","add",KEY,ROOT/"turn.mp4",ROOT/"launch.mp4",
                    "--title","20　浅瀬に帰る","--labels","旋回と加速","砂底からの発進",
                    "--note","同じカメラ操作で左に従来、右に更新版。ヒレの波と左右差で変わる速さを追う。",
                    "--settings","Apple M2 ／ Metal ／ 60 Hz ／ 左右同時 30 fps",
                    "--decision","通常版に採用","--report",ROOT/"index.html","--start","1.8",
                    "--revision",revision,"--command","python3 -I -S -B tools/gpu/swim-return.py restore",
                    "--attach",*other],check=True)


if __name__=="__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("action",choices=(*VERSIONS,"bench","film","report","publish","restore"))
    action = parser.parse_args().action
    if action in VERSIONS:
        capture(action)
    elif action=="bench":
        benchmark()
    elif action=="film":
        for name in CASES:
            film(name)
    elif action=="publish":
        publish()
    else:
        if action=="restore":
            restore_files(ROOT,ROOT,[KEY])
        page(ROOT)
