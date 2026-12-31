"""Blender entry point shared by the two offline studies."""
import hashlib
import json
from pathlib import Path
import runpy
import time

import bpy

out = Path(__file__).resolve().parent
bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = "CYCLES"
prefs = bpy.context.preferences.addons["cycles"].preferences
prefs.compute_device_type = "OPTIX"
prefs.refresh_devices()
for device in prefs.devices:
    device.use = device.type == "OPTIX" and "4070 Ti SUPER" in device.name
devices = [d.name for d in prefs.devices if d.use]
if len(devices) != 1:
    raise RuntimeError(f"Expected one RTX 4070 Ti SUPER on OptiX, got {devices}")
scene.cycles.device = "GPU"
scene.cycles.samples = 96
scene.cycles.use_denoising = True
scene.cycles.denoiser = "OPTIX"
scene.cycles.seed = 507
scene.cycles.max_bounces = 10
scene.render.resolution_x, scene.render.resolution_y = 1600, 900
scene.render.resolution_percentage = 100
scene.render.image_settings.file_format = "PNG"
scene.render.image_settings.color_mode = "RGB"

def render(filename):
    scene.render.filepath = str(out / filename)
    start = time.monotonic()
    status = bpy.ops.render.render(write_still=True)
    if "FINISHED" not in status or not (out / filename).is_file():
        raise RuntimeError(str(status))
    return round(time.monotonic() - start, 3)


study = runpy.run_path(str(out / "study.py"))
print("IGARAPE_DEVICE", prefs.compute_device_type, devices, flush=True)
details = study.get("details", {})
if "bake_samples" in details:
    # Configure the preview only after the last bake, including a probe
    # study that imports the street scene without baking its lightmap.
    settings = scene.cycles
    details["bake_settings"] = dict(seed=settings.seed, adaptive=settings.use_adaptive_sampling,
                                    max_bounces=settings.max_bounces, diffuse_bounces=settings.diffuse_bounces,
                                    transparent_max_bounces=settings.transparent_max_bounces)
    scene.cycles.samples = 48
    scene.cycles.use_adaptive_sampling = True
report = dict(**details, blender=bpy.app.version_string, engine=scene.render.engine,
              device=scene.cycles.device, backend=prefs.compute_device_type,
              devices=devices, samples=scene.cycles.samples,
              render_seconds=render("probe.png"))
if "bake_samples" in report:
    # Record exactly which files were used under their remote names.
    files = ["optix_job.py", "study.py", "light.settings", "geometry.bin", "light.bank"]
    files.extend(name for name in ("asase_sprigs.png", "bank.py") if (out / name).exists())
    report["sha256"] = {name: hashlib.sha256((out / name).read_bytes()).hexdigest() for name in files}
if "control" in study:
    study["control"]()
    report["control_seconds"] = render("control.png")
(out / "report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
print("IGARAPE_RENDER", report, flush=True)
