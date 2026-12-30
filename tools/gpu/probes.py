"""Bake a six-sided diffuse receiver at each wet grid point using the street geometry."""
from array import array
import math
from pathlib import Path
import runpy
import struct
import time

import bpy
from mathutils import Vector

out = Path(__file__).resolve().parent
source = runpy.run_path(str(out / "bank.py"), run_name="probe_scene")
scene, road = source["scene"], source["bank"]
assert source["area"] == "street"
# X, Z, depth and then signed direction. Each probe occupies one texel.
nx, nz, ny = 71, 105, 4
# Square-ish texture for Cycles, with the same linear order as the 3D volume.
width, height = nx*6, nz*ny
scene.cycles.samples = 1024
scene.cycles.use_adaptive_sampling = False
bpy.context.view_layer.update()
points, uv = array("f"), array("f")
floor = []
for z in range(nz):
    for x in range(nx):
        hit, p, _, _ = road.ray_cast(((x-35)/8, .04, z/8-7), (0,-1,0), distance=.6)
        floor.append(p.y if hit else 0.)
if min(floor) > -.20:
    raise ValueError("Missing flooded hollows")

# A tiny triangle per direction. Keep receivers invisible to one another and
# to bounce rays. Clamp layers below the bottom to 12 mm above the bed.
directions = [(1,0,0),(-1,0,0),(0,1,0),(0,-1,0),(0,0,1),(0,0,-1)]
for normal in directions:
    n = Vector(normal)
    a = n.orthogonal().normalized()*.0004
    b = n.cross(a)
    for k in range(ny):
        for i, y in enumerate(floor):
            pos = Vector(((i%nx-35)/8,max(-.1*k,y+.012),i//nx/8-7))
            index = len(points)//9
            u, v = index%width, index//width
            for off, s, t in ((-a-b,.04,.04),(a-b,.96,.04),(b,.50,.96)):
                points.extend(pos+off)
                uv.extend(((u+s)/width,(v+t)/height))

mesh = bpy.data.meshes.new("Ambient cubes")
count = width*height
mesh.vertices.add(count*3)
mesh.vertices.foreach_set("co",points)
mesh.loops.add(count*3)
mesh.loops.foreach_set("vertex_index",array("i",range(count*3)))
mesh.polygons.add(count)
mesh.polygons.foreach_set("loop_start",array("i",range(0,count*3,3)))
mesh.uv_layers.new().uv.foreach_set("vector",uv)
mesh.update(calc_edges=True)
image = bpy.data.images.new("Irradiance",width=width,height=height,alpha=True,float_buffer=True)
image.colorspace_settings.name = "Non-Color"
mat = bpy.data.materials.new("Diffuse receiver")
nodes = mat.node_tree.nodes
nodes.clear()
diffuse = nodes.new("ShaderNodeBsdfDiffuse")
mat.node_tree.links.new(diffuse.outputs[0],nodes.new("ShaderNodeOutputMaterial").inputs["Surface"])
target = nodes.new("ShaderNodeTexImage")
target.image = image
nodes.active = target
mesh.materials.append(mat)
obj = bpy.data.objects.new(mesh.name,mesh)
scene.collection.objects.link(obj)
obj.visible_shadow = obj.visible_diffuse = obj.visible_glossy = obj.visible_transmission = False
bpy.ops.object.select_all(action="DESELECT")
obj.select_set(True)
bpy.context.view_layer.objects.active = obj
start = time.monotonic()
print("BANK_BAKE_BEGIN GPU",scene.cycles.samples,flush=True)
result = bpy.ops.object.bake(type="DIFFUSE",pass_filter={"INDIRECT"},margin=0,
                             use_clear=True,target="IMAGE_TEXTURES")
elapsed = time.monotonic()-start
print("BANK_BAKE_END",result,elapsed,flush=True)
values = array("f",[0])*(count*4)
image.pixels.foreach_get(values)
valid = sum(a>.5 for a in values[3::4])
if "FINISHED" not in result or valid != count or not all(map(math.isfinite,values)):
    raise ValueError(f"Probe coverage {valid}/{count}")
packed = bytearray(count*4)
stats = []
for face in range(6):
    levels = []
    for idx in range(face*count//6,(face+1)*count//6):
        rgb = values[4*idx:4*idx+3]
        levels.append(sum(rgb)/3)
        for channel, value in enumerate(rgb):
            packed[4*idx+channel] = round(255*math.sqrt(max(0,min(1,value))))
        packed[4*idx+3] = 255
    levels.sort()
    stats.append([round(levels[int(len(levels)*p)],5) for p in (.1,.5,.9)])
if stats[3][1] < .005:
    raise ValueError(f"No ground bounce {stats}")
header = struct.pack("<8sQIII",b"ASCUBE01",source["key"],nx,nz,ny)
(out/"light.bank").write_bytes(header+packed)
details = dict(probes=count//6, valid=valid, deciles=stats, bake_samples=scene.cycles.samples,
               bake_seconds=round(elapsed,3))
obj.hide_render = True
scene.cycles.samples = 48
