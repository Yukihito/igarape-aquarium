"""Check the Blender job against the Mac inputs before recording a candidate."""
import hashlib
import json
import sys
from pathlib import Path

GPU = Path(__file__).resolve().parent


def digest(path):
    h = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            h.update(block)
    return h.hexdigest()


def verify(product, directory):
    probes = product == "swimmers"
    report = json.loads((directory / "report.json").read_text())
    files = {"geometry.bin": directory / "geometry.bin", "light.bank": directory / "light.bank",
             "optix_job.py": GPU / "optix_job.py", "light.settings": GPU / "light.settings",
             "study.py": GPU / ("probes.py" if probes else "bank.py")}
    if probes:
        files["bank.py"] = GPU / "bank.py"
    if product != "estate":
        files["asase_sprigs.png"] = GPU.parents[1] / "assets/asase_sprigs.png"
    settings = dict(line.split("=", 1) for line in files["light.settings"].read_text().splitlines())
    expected = dict(blender="5.2.6 LTS", engine="CYCLES", backend="OPTIX", device="GPU",
                    bake_settings=dict(adaptive=False, **{key: int(settings[key]) for key in
                        ("seed", "max_bounces", "diffuse_bounces", "transparent_max_bounces")}),
                    bake_samples=int(settings["probe_samples" if probes else "map_samples"]))
    if probes:
        expected.update(probes=71*105*4, valid=71*105*4*6)
    else:
        expected["area"] = product
    for key, value in expected.items():
        if report.get(key) != value:
            raise ValueError(f"{key}: expected {value}, got {report.get(key)}")
    if set(report["sha256"]) != set(files):
        raise ValueError("Unexpected bake inputs")
    for name, path in files.items():
        if digest(path) != report["sha256"][name]:
            raise ValueError(f"Different file during {product} bake: {name}")
    print(f"{product}: verified {len(files)} files, {report['bake_samples']} samples")


if __name__ == "__main__":
    verify(sys.argv[1], Path(sys.argv[2]))
