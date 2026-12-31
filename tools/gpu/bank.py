"""Bake diffuse indirect illumination without the receiver albedo, one scene region per job."""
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
regions = {b"ASBANK02": ("bank",768,640), b"ASROAD01": ("street",1024,1024),
           b"ASFLAT01": ("estate",1024,1024)}
if magic not in regions or (width,height) != regions[magic][1:]:
    raise ValueError("Unknown bank geometry")
area = regions[magic][0]
scene = bpy.context.scene
# The app records this same recipe. Preview samples are independent.
settings = dict(line.split("=", 1) for line in (out / "light.settings").read_text().splitlines())
scene.cycles.seed = int(settings["seed"])
scene.cycles.samples = int(settings["probe_samples" if __name__ == "probe_scene" else "map_samples"])
scene.cycles.use_adaptive_sampling = False
scene.cycles.max_bounces = int(settings["max_bounces"])
scene.cycles.diffuse_bounces = int(settings["diffuse_bounces"])
scene.cycles.transparent_max_bounces = int(settings["transparent_max_bounces"])
scene.world = bpy.data.worlds.new("Open morning")
scene.world.color = tuple(map(float, settings["world_rgb"].split(",")))
bpy.ops.object.light_add(type="SUN")
lamp = bpy.context.object
lamp.rotation_euler = (-Vector(sun)).to_track_quat("-Z", "Y").to_euler()
lamp.data.energy = float(settings["sun_energy"])
lamp.data.angle = float(settings["sun_angle"])
lamp.data.color = tuple(map(float, settings["sun_rgb"].split(",")))

# Linear reflectances. Keep fine surface detail in the real-time shaders.
kinds = {}
offset = 37
for _ in range(data[36]):
    kind, length = data[offset:offset+2]
    offset += 2
    kinds[data[offset:offset+length].decode("ascii")] = kind
    offset += length
receivers = {
    "bank": {"Pavement", "Soil", "Curb"},
    "street": {"Pavement", "Soil", "Bark", "Curb"},
    "estate": {"Building", "Window", "Railing"},
}[area]
names = {idx: name for name,idx in kinds.items()}
albedo = {"Pavement":(.30,.275,.243), "Soil":(.116,.082,.049), "Sprig":(.143,.295,.044),
          "Litter":(.24,.134,.048), "Stone":(.2,.18,.153), "Grit":(.265,.234,.194),
          "Manhole":(.13,.126,.114), "Window":(.19,.21,.205), "Pole":(.36,.35,.32)}
atlas = bpy.data.images.new("Bounce", width=width, height=height,
                             alpha=True, float_buffer=True)
atlas.colorspace_settings.name = "Non-Color"
if area != "estate":
    sprigs = bpy.data.images.load(str(out / "asase_sprigs.png"))
    if sprigs.channels != 4 or min(sprigs.size) < 2:
        raise ValueError("Missing grass coverage")
    sprigs.pack()
else:
    # The distant terraces have no modelled ground below the horizon.
    bpy.ops.mesh.primitive_plane_add(size=900, location=(0,-.15,0), rotation=(-math.pi/2,0,0))
    lawn = bpy.data.materials.new("Meadow")
    lawn.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (.147,.184,.094,1)
    bpy.context.object.data.materials.append(lawn)


def material(kind):
    mat = bpy.data.materials.new(f"Bank {kind}")
    tree = mat.node_tree
    nodes, link = tree.nodes, tree.links.new
    nodes.clear()
    tint = nodes.new("ShaderNodeAttribute")
    tint.attribute_name = "reflectance"
    rgb = tint.outputs["Vector"]
    if kind == "Sprig":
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
    if kind in ("Sprig", "Butterbur", "ShootLeaf", "CrownLeaf"):
        leaf = nodes.new("ShaderNodeBsdfTranslucent")
        link(rgb, leaf.inputs["Color"])
        film = nodes.new("ShaderNodeMixShader")
        film.inputs[0].default_value = .34
        link(surface, film.inputs[1])
        link(leaf.outputs[0], film.inputs[2])
        surface = film.outputs[0]
    if kind == "Sprig":
        mask = nodes.new("ShaderNodeMixShader")
        link(coverage.outputs[0], mask.inputs[0])
        link(nodes.new("ShaderNodeBsdfTransparent").outputs[0], mask.inputs[1])
        link(surface, mask.inputs[2])
        surface = mask.outputs[0]
    if kind == "Railing":
        bars = nodes.new("ShaderNodeMixShader")
        bars.inputs[0].default_value = .25
        link(nodes.new("ShaderNodeBsdfTransparent").outputs[0], bars.inputs[1])
        link(surface, bars.inputs[2])
        surface = bars.outputs[0]
    link(surface, nodes.new("ShaderNodeOutputMaterial").inputs["Surface"])
    if kind in receivers:
        target = nodes.new("ShaderNodeTexImage")
        target.image = atlas
        nodes.active = target
    return mat


def build(receiver):
    points, kinds, uvs, colors = array("f"), [], array("f"), array("f")
    for kind, flag, *values in struct.iter_unpack("<BB30f", memoryview(data)[offset:]):
        if flag != receiver:
            continue
        kind = names[kind]
        kinds.append(kind)
        for j in (0,10,20):
            x,y,z,r,g,b,u,v,s,t = values[j:j+10]
            points.extend((x,y,z))
            # Bake pixels are bottom-up in Blender. Store that row order as-is
            # and use the identical numeric UV in Metal, without a second flip.
            uvs.extend((s/width,t/height) if receiver else (u,1-v))
            base = albedo.get(kind, (r*r,g*g,b*b))
            if kind in ("Pavement", "Curb", "Soil") and y < .012:
                base = tuple(c*.60 for c in base)
            if __name__ == "probe_scene" and kind == "Pavement" and u > 0:
                # At swimming distance the exposed sand dominates the lower
                # hemisphere. Follow the apron in Metal's fracture shader.
                t = max(0., min(1., (u-.028)/.11))
                t = t*t*(3-2*t)
                base = tuple(a*(1-t)+b*t for a,b in zip(base,(.228,.145,.072)))
            colors.extend(base)
    mesh = bpy.data.meshes.new("Receivers" if receiver else "Surroundings")
    count = 3*len(kinds)
    mesh.vertices.add(count)
    mesh.vertices.foreach_set("co", points)
    mesh.loops.add(count)
    mesh.loops.foreach_set("vertex_index", array("i",range(count)))
    mesh.polygons.add(len(kinds))
    mesh.polygons.foreach_set("loop_start", array("i",range(0,count,3)))
    mesh.update(calc_edges=True)
    if receiver and set(kinds) != receivers:
        raise ValueError(f"Unexpected receiving surfaces: {set(kinds)}")
    if not receiver and area != "estate" and "Sprig" not in kinds:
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
if __name__ != "probe_scene":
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
    split, other = {"bank": (320, "kerb"), "street": (608, "wood_and_kerb"),
                    "estate": (0, "walls")}[area]
    regions = {"ground": [], other: []} if split else {other: []}
    for i in range(0,len(values),4):
        if values[i+3] < .5:
            continue
        rgb = values[i:i+3]
        x = (i//4)%width
        zone = "ground" if x < split else other
        regions[zone].append(sum(rgb)/3)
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
    details = dict(area=area, bake_seconds=round(elapsed,3), bake_samples=scene.cycles.samples,
                   receivers=len(bank.data.polygons), surroundings=len(surroundings.data.polygons),
                   irradiance_deciles=stats)
# Simple diagnostic render to see the cropped geometry and verify the OptiX
# configuration in the same process. This does not supply the lightmap.
eye, aim = {
    "bank": ((2.65,1.33,-4.8),(4.44,.01,-5.53)),
    "street": ((.2,1.4,-2.),(-4.5,1.,-6.)),
    "estate": ((2.,9.,-57.),(27.,6.,-88.)),
}[area]
bpy.ops.object.camera_add(location=eye)
cam = scene.camera = bpy.context.object
toward = (cam.location-Vector(aim)).normalized()
right = Vector((0,1,0)).cross(toward).normalized()
cam.rotation_euler = Matrix((right, toward.cross(right), toward)).transposed().to_euler()
cam.data.lens = 32
