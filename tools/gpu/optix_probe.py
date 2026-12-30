"""Standalone Cycles material study for the Mac-to-Windows render check."""
import json
import math
from pathlib import Path
from random import Random
import time

import bpy
from mathutils import Vector

out = Path(__file__).resolve().parent
rng = Random(507)
tau = math.tau
sin, cos = math.sin, math.cos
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
scene.render.filepath = str(out / "probe.png")
scene.world = bpy.data.worlds.new("Open sky")
scene.world.color = (0.20, 0.29, 0.38)
scene.view_settings.view_transform = "AgX"
scene.view_settings.look = "AgX - Medium High Contrast"


def material(name, color, rough, grain=0, scale=50):
    mat = bpy.data.materials.new(name)
    tree = mat.node_tree
    bsdf = tree.nodes.get("Principled BSDF")
    bsdf.inputs["Base Color"].default_value = (*color, 1)
    bsdf.inputs["Roughness"].default_value = rough
    if grain:
        tex = tree.nodes.new("ShaderNodeTexCoord")
        noise = tree.nodes.new("ShaderNodeTexNoise")
        noise.inputs["Scale"].default_value = scale
        noise.inputs["Detail"].default_value = 3
        tree.links.new(tex.outputs["Object"], noise.inputs["Vector"])
        bump = tree.nodes.new("ShaderNodeBump")
        bump.inputs["Distance"].default_value = grain
        bump.inputs["Strength"].default_value = 0.52
        tree.links.new(noise.outputs["Fac"], bump.inputs["Height"])
        tree.links.new(bump.outputs["Normal"], bsdf.inputs["Normal"])
    return mat, bsdf


def mesh(name, vertices, faces, mat):
    data = bpy.data.meshes.new(name)
    data.from_pydata(vertices, [], faces)
    data.materials.append(mat)
    data.update()
    obj = bpy.data.objects.new(name, data)
    scene.collection.objects.link(obj)
    for face in data.polygons:
        face.use_smooth = True
    return obj


# A ribbed coil tests curved silhouettes, fine shadows and warm, layered pigment.
def shell():
    ivory, surface = material("Limestone and nacre", (0.81, 0.59, 0.36), 0.34, 0.004, 85)
    surface.inputs["Coat Weight"].default_value = 0.16
    pigment = ivory.node_tree.nodes.new("ShaderNodeVertexColor")
    pigment.layer_name = "bands"
    ivory.node_tree.links.new(pigment.outputs["Color"], surface.inputs["Base Color"])
    vertices, faces, colors = [], [], []
    steps, sides = 1440, 80
    for i in range(steps + 1):
        t = (i / steps - 1) * 4.5 * tau
        a = t - 0.73
        r = 1.17 * math.exp(0.102 * t)
        lip = math.exp(t * 19)
        for j in range(sides):
            u = j * tau / sides
            wave = t + 0.078 * cos(u) + 0.032 * sin(2 * u) + 0.008 * sin(9 * t + u)
            rib = (0.5 + 0.5 * cos(51 * wave + 0.9 * sin(4 * t))) ** 3
            width = r * (0.339 + 0.018 * rib + 0.022 * lip)
            radius = r + width * cos(u)
            angle = a + 0.06 * cos(u) * lip
            vertices.append((radius * cos(angle), radius * sin(angle), width * 1.36 * sin(u)))
            band = 0.5 + 0.5 * sin(19 * wave + 0.55 * sin(t * 5))
            stain = (band ** 4 * 0.93 + 0.035 * rib) * (1 - lip)
            colors.append((0.86 - 0.54 * stain, 0.67 - 0.61 * stain, 0.43 - 0.42 * stain, 1))
            if i:
                k, n = i * sides + j, i * sides + (j + 1) % sides
                faces.append((k - sides, k, n, n - sides))
    obj = mesh("Spiral", vertices, faces, ivory)
    attr = obj.data.color_attributes.new(name="bands", type="FLOAT_COLOR", domain="POINT")
    attr.data.foreach_set("color", [v for c in colors for v in c])
    wall = obj.modifiers.new("Lip", "SOLIDIFY")
    wall.thickness = 0.018
    wall.offset = -1
    obj.rotation_euler = (0.26, -0.10, 0)
    rot = obj.rotation_euler.to_matrix()
    obj.location = (0.46, 0.26, -min((rot @ Vector(v)).z for v in vertices) - 0.035)


shell()
stone, _ = material("Damp sand", (0.36, 0.30, 0.21), 0.56, 0.023, 58)
bpy.ops.mesh.primitive_plane_add(size=60)
bpy.context.object.data.materials.append(stone)
glass, g = material("Sea glass", (0.23, 0.80, 0.75), 0.075)
g.inputs["Transmission Weight"].default_value = 1
g.inputs["IOR"].default_value = 1.47
bpy.ops.mesh.primitive_uv_sphere_add(segments=96, ring_count=64, radius=0.47, location=(-1.33, -0.48, 0.46))
bpy.context.object.data.materials.append(glass)
bpy.ops.object.shade_smooth()

# Batch the gravel into a few meshes so the probe stays small.
for idx, color in enumerate([(0.09, 0.085, 0.07), (0.26, 0.18, 0.10), (0.61, 0.51, 0.36), (0.13, 0.16, 0.15)]):
    gravel, _ = material(f"Grit {idx}", color, 0.48, 0.005)
    verts, faces = [], []
    for _ in range(550):
        x, y = rng.uniform(-4.5, 4.5), rng.uniform(-3, 6)
        dist = min(math.hypot(x + 1.33, y + 0.48) - 0.5, math.hypot(x - 0.46, y - 0.26) - 1.44)
        size = 0.008 + rng.random() ** 5 * (0.24 if y > 1.7 or abs(x) > 2.45 else 0.072)
        if dist < size:
            continue
        base = len(verts)
        spin = rng.random() * tau
        for h in range(6):
            lat = (h / 5 - 0.5) * math.pi
            for j in range(10):
                phi = j * tau / 10
                w = size * cos(lat) * rng.uniform(0.89, 1.11)
                dx, dy = w * cos(phi), w * 0.68 * sin(phi)
                verts.append((x + dx * cos(spin) - dy * sin(spin), y + dy * cos(spin) + dx * sin(spin), 0.53 * size * sin(lat)))
                if h:
                    k, n = base + h * 10 + j, base + h * 10 + (j + 1) % 10
                    faces.append((k - 10, n - 10, n, k))
    mesh(f"Gravel {idx}", verts, faces, gravel)

# Off-camera foliage casts broken morning light across the ground.
leaves, _ = material("Canopy", (0.075, 0.16, 0.035), 0.6)
verts, faces = [], []
for _ in range(235):
    x, y = rng.uniform(-5, 5), rng.uniform(-4, 6)
    if math.hypot((x + 0.35) * 0.75, y) < rng.uniform(1.25, 2.55):
        continue
    a = rng.random() * tau
    k = len(verts)
    for j in range(12):
        u = tau * j / 12
        dx, dy = 0.6 * cos(u), 0.24 * sin(u)
        verts.append((x - 3.2 + dx*cos(a) - dy*sin(a), y + 2.4 + dx*sin(a) + dy*cos(a), 4))
    faces.append(tuple(range(k, k + 12)))
canopy = mesh("Dapple", verts, faces, leaves)
canopy.visible_camera = False
bpy.ops.object.light_add(type="SUN", location=(-3.2, 2.4, 4))
sun = bpy.context.object
sun.rotation_euler = (-sun.location).to_track_quat("-Z", "Y").to_euler()
sun.data.energy = 5
sun.data.angle = 0.067
sun.data.color = (1, 0.88, 0.68)
bpy.ops.object.light_add(type="AREA", location=(1.4, -1.8, 4.2))
fill = bpy.context.object
fill.data.energy = 92
fill.data.size = 4
fill.data.color = (0.70, 0.87, 1)
bpy.ops.object.camera_add(location=(0, -6.3, 5.1))
cam = scene.camera = bpy.context.object
focus = Vector((0, 0.0, 0.42))
cam.rotation_euler = (focus - cam.location).to_track_quat("-Z", "Y").to_euler()
cam.data.lens = 54
cam.data.dof.use_dof = True
cam.data.dof.focus_distance = (cam.location - focus).length
cam.data.dof.aperture_fstop = 0.36

start = time.monotonic()
print("IGARAPE_DEVICE", prefs.compute_device_type, devices, flush=True)
status = bpy.ops.render.render(write_still=True)
if "FINISHED" not in status or not (out / "probe.png").is_file():
    raise RuntimeError(str(status))
report = dict(blender=bpy.app.version_string, engine=scene.render.engine,
              device=scene.cycles.device, backend=prefs.compute_device_type,
              devices=devices, samples=scene.cycles.samples,
              render_seconds=round(time.monotonic() - start, 3))
(out / "report.json").write_text(json.dumps(report, indent=2), encoding="utf-8")
print("IGARAPE_RENDER", report, flush=True)
