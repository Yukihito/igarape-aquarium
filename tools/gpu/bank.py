"""Bake uncoloured diffuse indirect irradiance on the actual east bank receivers."""
from array import array
import math
from pathlib import Path
import struct
import time

import bpy
from mathutils import Matrix, Vector

out = Path(__file__).resolve().parent
data = (out / "geometry.bin").read_bytes()
magic, key, width, height, *sun = struct.unpack_from("<8sQII3f", data)
if magic != b"ASBANK02" or (width, height) != (768, 640):
    raise ValueError("Unknown bank geometry")
scene = bpy.context.scene
scene.cycles.samples = 768
scene.cycles.use_adaptive_sampling = False
scene.cycles.max_bounces = 5
scene.cycles.diffuse_bounces = 3
scene.cycles.transparent_max_bounces = 20
scene.world = bpy.data.worlds.new("Open morning")
scene.world.color = (.32, .39, .50)
bpy.ops.object.light_add(type="SUN")
lamp = bpy.context.object
lamp.rotation_euler = (-Vector(sun)).to_track_quat("-Z", "Y").to_euler()
lamp.data.energy = 3.4
lamp.data.angle = .085
lamp.data.color = (1, .95, .83)

# Linear reflectances. Keep fine surface detail in the real-time shaders.
kinds = {}
offset = 37
for _ in range(data[36]):
    kind, length = data[offset:offset+2]
    offset += 2
    kinds[data[offset:offset+length].decode("ascii")] = kind
    offset += length
asphalt, soil, kerb = kinds["Pavement"], kinds["Soil"], kinds["Curb"]
stone, litter, grit = kinds["Stone"], kinds["Litter"], kinds["Grit"]
butterbur, grass, shoot = kinds["Butterbur"], kinds["Sprig"], kinds["ShootLeaf"]
albedo = {asphalt:(.30,.275,.243), soil:(.116,.082,.049), grass:(.143,.295,.044),
          litter:(.24,.134,.048), stone:(.2,.18,.153), grit:(.265,.234,.194)}
atlas = bpy.data.images.new("Bounce", width=width, height=height,
                             alpha=True, float_buffer=True)
atlas.colorspace_settings.name = "Non-Color"
sprigs = bpy.data.images.load(str(out / "asase_sprigs.png"))
if sprigs.channels != 4 or min(sprigs.size) < 2:
    raise ValueError("Missing grass coverage")
sprigs.pack()


def material(kind):
    mat = bpy.data.materials.new(f"Bank {kind}")
    tree = mat.node_tree
    nodes, link = tree.nodes, tree.links.new
    nodes.clear()
    tint = nodes.new("ShaderNodeAttribute")
    tint.attribute_name = "reflectance"
    rgb = tint.outputs["Vector"]
    if kind == grass:
        texture = nodes.new("ShaderNodeTexImage")
        texture.image = sprigs
        coords = nodes.new("ShaderNodeUVMap")
        coords.uv_map = "BankUV"
        link(coords.outputs["UV"], texture.inputs["Vector"])
        # Match leafShadow coverage. Approximate the leaf colour with its
        # mean reflectance so the atlas background cannot bleed into the bed.
        coverage = nodes.new("ShaderNodeMath")
        coverage.operation = "GREATER_THAN"
        coverage.inputs[1].default_value = .51
        link(texture.outputs["Alpha"], coverage.inputs[0])
    diffuse = nodes.new("ShaderNodeBsdfDiffuse")
    link(rgb, diffuse.inputs["Color"])
    surface = diffuse.outputs[0]
    if kind in (grass, butterbur, shoot):
        leaf = nodes.new("ShaderNodeBsdfTranslucent")
        link(rgb, leaf.inputs["Color"])
        film = nodes.new("ShaderNodeMixShader")
        film.inputs[0].default_value = .34
        link(surface, film.inputs[1])
        link(leaf.outputs[0], film.inputs[2])
        surface = film.outputs[0]
    if kind == grass:
        mask = nodes.new("ShaderNodeMixShader")
        link(coverage.outputs[0], mask.inputs[0])
        link(nodes.new("ShaderNodeBsdfTransparent").outputs[0], mask.inputs[1])
        link(surface, mask.inputs[2])
        surface = mask.outputs[0]
    link(surface, nodes.new("ShaderNodeOutputMaterial").inputs["Surface"])
    if kind in (asphalt, soil, kerb):
        target = nodes.new("ShaderNodeTexImage")
        target.image = atlas
        nodes.active = target
    return mat


def build(receiver):
    points, kinds, uvs, colors = [], [], array("f"), array("f")
    for kind, flag, *values in struct.iter_unpack("<BB30f", memoryview(data)[offset:]):
        if flag != receiver:
            continue
        kinds.append(kind)
        for j in (0,10,20):
            x,y,z,r,g,b,u,v,s,t = values[j:j+10]
            points.append((x,y,z))
            # Bake pixels are bottom-up in Blender. Store that row order as-is
            # and use the identical numeric UV in Metal, without a second flip.
            uvs.extend((s/width,t/height) if receiver else (u,1-v))
            base = albedo.get(kind, (r*r,g*g,b*b))
            if kind in (asphalt, kerb, soil) and y < .012:
                base = tuple(c*.60 for c in base)
            colors.extend(base)
    mesh = bpy.data.meshes.new("Receivers" if receiver else "Surroundings")
    mesh.from_pydata(points, [], [(i,i+1,i+2) for i in range(0,len(points),3)])
    if not receiver and grass not in kinds:
        raise ValueError("Grass missing from the bank export")
    slots = {k:i for i,k in enumerate(sorted(set(kinds)))}
    for k in slots:
        mesh.materials.append(material(k))
    mesh.polygons.foreach_set("material_index", array("i", (slots[k] for k in kinds)))
    mesh.uv_layers.new(name="BankUV").uv.foreach_set("vector", uvs)
    mesh.attributes.new("reflectance","FLOAT_VECTOR","POINT").data.foreach_set("vector", colors)
    mesh.update()
    obj = bpy.data.objects.new(mesh.name, mesh)
    scene.collection.objects.link(obj)
    return obj


surroundings = build(False)
bank = build(True)
bpy.ops.object.select_all(action="DESELECT")
bank.select_set(True)
bpy.context.view_layer.objects.active = bank
start = time.monotonic()
print("BANK_BAKE_BEGIN", scene.cycles.device, scene.cycles.samples, flush=True)
status = bpy.ops.object.bake(type="DIFFUSE", pass_filter={"INDIRECT"}, use_clear=True,
                             margin=2, margin_type="EXTEND", target="IMAGE_TEXTURES")
elapsed = time.monotonic()-start
print("BANK_BAKE_END", status, elapsed, flush=True)
if "FINISHED" not in status:
    raise RuntimeError(str(status))
values = array("f", [0])*(width*height*4)
atlas.pixels.foreach_get(values)
if not all(math.isfinite(x) for x in values):
    raise ValueError("Non-finite bake")
# Square-root encode RGB to retain precision in dim crevices. Alpha marks
# coverage only. Never put the direct sun, sky visibility or AO into the map.
packed = bytearray(len(values))
regions = {"ground": [], "kerb": []}
for i in range(0,len(values),4):
    if values[i+3] < .5:
        continue
    rgb = values[i:i+3]
    regions["ground" if (i//4)%width < 320 else "kerb"].append(sum(rgb)/3)
    for channel, light in enumerate(rgb):
        packed[i+channel] = round(255*math.sqrt(min(1,max(0,light))))
    packed[i+3] = 255
stats = {}
for name, samples in regions.items():
    samples.sort()
    if not samples or samples[-1] < .001:
        raise ValueError(f"Empty indirect pass on {name}")
    stats[name] = [round(samples[int(len(samples)*q)],5) for q in (.1,.5,.9)]
(out / "light.bank").write_bytes(data[:24]+b"RGBA"+packed)
details = dict(bake_seconds=round(elapsed,3), bake_samples=scene.cycles.samples,
               receivers=len(bank.data.polygons), surroundings=len(surroundings.data.polygons),
               irradiance_deciles=stats)
# Simple diagnostic render to see the cropped geometry and verify the OptiX
# configuration in the same process. This does not supply the lightmap.
scene.cycles.samples = 48
scene.cycles.use_adaptive_sampling = True
bpy.ops.object.camera_add(location=(2.65,1.33,-4.8))
cam = scene.camera = bpy.context.object
toward = (cam.location-Vector((4.44,.01,-5.53))).normalized()
right = Vector((0,1,0)).cross(toward).normalized()
cam.rotation_euler = Matrix((right, toward.cross(right), toward)).transposed().to_euler()
cam.data.lens = 32
