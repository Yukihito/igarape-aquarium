"""Mounted specimen study. Run inside Blender via optix_job.py."""
from array import array
import csv
import json
from math import asin, hypot, pi, sin
from pathlib import Path
import struct

import bpy
from mathutils import Matrix, Vector

out = Path(__file__).resolve().parent
config = json.loads((out / "scene.json").read_text())
if config["version"] != 1:
    raise ValueError("Unsupported specimen export")
scene = bpy.context.scene
width, height = config["size"]
scene.render.resolution_x, scene.render.resolution_y = width, height
scene.view_settings.view_transform = "Standard"
scene.cycles.samples = 384
scene.cycles.adaptive_threshold = 0.006
scene.cycles.transparent_max_bounces = 24
scene.cycles.seed = 507


def camera():
    bpy.ops.object.camera_add()
    cam = scene.camera = bpy.context.object
    center, right, up, toward = [Vector(config[k][:3]) for k in
                                 ("center_time", "right_width", "up_height", "toward_animated")]
    hw, hh = config["right_width"][3], config["up_height"][3]
    cam.data.type = "ORTHO"
    cam.data.sensor_fit = "HORIZONTAL"
    cam.data.ortho_scale = hw * 2
    cam.matrix_world = Matrix((right, up, toward)).transposed().to_4x4()
    cam.location = center + toward * 1.5
    bpy.context.view_layer.update()
    deps = bpy.context.evaluated_depsgraph_get()
    vp = cam.calc_matrix_camera(deps, x=width, y=height) @ cam.matrix_world.inverted()
    # Compare all four corners of Metal's orthographic frame in pixel units.
    error = 0
    for x in (-1, 1):
        for y in (-1, 1):
            point = vp @ (center + right * (hw*x) + up * (hh*y))
            error = max(error, abs(point.x-x)*width/2, abs(point.y-y)*height/2)
    if error > 0.01:
        raise ValueError(f"Camera mismatch: {error} pixels")
    return error


def smooth(lo, hi, x):
    t = min(1, max(0, (x-lo)/(hi-lo)))
    return t*t*(3-2*t)


def surface(name, tint, u, v, y):
    """Display-space pigment, variation strength and coverage before ray lighting."""
    amount, alpha, phase, weight = 0.9, 1, 0, 0
    if name in ("LobeRoot", "LobeBlade", "TailRoot", "TailBlade"):
        edge = 1-smooth(0, .08, min(u, 1-u, 1-v))
        if name.startswith("Tail"):
            core = 4*u*(1-u)
            tissue = 1-smooth(.12, .53+.10*core, v)
            root = (.563, .492, .376)
            fibre = sin(13*u+.52*v)**8
            film = .35+.29*edge+.22*(1-v)+.086*fibre
            end = .52+.1*core
        else:
            core = sin(pi*u)
            tissue = 1-smooth(.08, .43+.18*core, v)
            root = (.544, .522, .448)
            # Interpolate phase across triangles and resolve the fibres at shading time.
            phase = 37*(1-u)+.85*v+.44*sin(5*u+v)
            weight = .08
            fibre = 0
            film = .285+.32*edge+.15*fibre+.30*(1-v)
            end = .46+.24*core
        if name.endswith("Blade"):
            alpha = 1+(min(1, film)-1)*smooth(.25, end, v)
        tint = [a+(b-a)*tissue+edge*(.14-.19*tissue)+.058*fibre for a,b in zip(tint,root)]
        amount = .18+.43*tissue
    elif name == "Eye":
        stalk = smooth(.98, 1.10, hypot(u,v))
        tint = [a+(b*.86-a)*stalk for a,b in zip((.145,.117,.089), tint)]
        amount = .08+.57*stalk
    elif name == "Cuticle":
        t, side = u % 1, abs(v)
        dorsal = smooth(-.008,.010,y)*smooth(-.08,0,u)
        crease = (1-smooth(.012,.155,min(t,1-t)))*dorsal
        field = smooth(.02,.21,side)*(1-smooth(.74,.99,side))*dorsal
        field *= smooth(.04,.32,t)*(1-smooth(.66,.89,t))
        phase = 2*pi*(asin(min(side,1))*12.5+t*(.73+side*2.45))
        weight = .052*field
        soft = .44+.56*smooth(-.40,.36,u)
        tint = [(a+b*soft+.038*field)*(1-.16*crease)
                for a,b in zip(tint,(-.042,.008,.056))]
        amount = .73
    elif name == "Appendage":
        amount = 1-.59*2**(-.45*u)
    elif name == "Pikaia":
        alpha, amount = (.55 if v < 1.5 else .44), 0
    return tint, amount, alpha, phase, weight


class Nodes:
    """Small socket helpers for the material and studio node trees."""
    def __init__(self, tree):
        self.tree = tree
        tree.nodes.clear()

    def make(self, kind, **props):
        n = self.tree.nodes.new("ShaderNode"+kind)
        for key, value in props.items():
            setattr(n, key, value)
        return n

    def plug(self, node, socket, value):
        if isinstance(value, bpy.types.NodeSocket):
            self.tree.links.new(value, node.inputs[socket])
        else:
            node.inputs[socket].default_value = value

    def math(self, op, a, b):
        n = self.make("Math", operation=op)
        self.plug(n, 0, a)
        self.plug(n, 1, b)
        return n.outputs[0]

    def vec(self, op, a, b):
        n = self.make("VectorMath", operation=op)
        self.plug(n, 0, a)
        self.plug(n, "Scale" if op == "SCALE" else 1, b)
        return n.outputs["Value" if op == "DOT_PRODUCT" else "Vector"]

    def gamma(self, color, exponent):
        n = self.make("Gamma")
        self.plug(n, 0, color)
        self.plug(n, 1, exponent)
        return n.outputs[0]

    def split(self, v):
        n = self.make("SeparateXYZ")
        self.plug(n, 0, v)
        return tuple(n.outputs)

    def attr(self, name, output="Vector"):
        return self.make("Attribute", attribute_name=name).outputs[output]


def pigment(g, image, rest, fine):
    # assets/shaders/animal_material.h::shellPigment. Both layers stay in bind space.
    p = g.split(rest)
    normal = g.attr("bind_normal")
    square = g.vec("MULTIPLY", normal, normal)
    fourth = g.vec("MULTIPLY", square, square)
    total = g.vec("DOT_PRODUCT", fourth, (1,1,1))
    w = g.split(g.vec("SCALE", fourth, g.math("DIVIDE", 1, total)))

    def layer(order, metres, row):
        value = (-.600,-.443,-.255)
        x,y,z = order
        for i,u,v,dx,dy in ((x,z,y,.31,.23+row),(y,x,z,.51,.50+row),(z,x,y,.51,.67-row)):
            uv = g.make("CombineXYZ")
            g.plug(uv, 0, p[u])
            g.plug(uv, 1, p[v])
            # Metal's texture origin is at the top left.
            coord = g.vec("MULTIPLY", uv.outputs[0], (1/metres,-1/metres,0))
            tex = g.make("TexImage", image=image, extension="MIRROR")
            g.plug(tex, 0, g.vec("ADD", coord, (dx,1-dy,0)))
            value = g.vec("ADD", value, g.vec("SCALE", tex.outputs[0], w[i]))
        return value

    color = layer((0,1,2), .45, -.21)
    if fine:
        color = g.vec("ADD", color, g.vec("SCALE", layer((2,0,1), .139, .29), fine))
    gray = g.vec("DOT_PRODUCT", color, (.26,.60,.14))
    return g.vec("ADD", g.vec("SCALE", color, .37*1.16), g.math("MULTIPLY", gray, .63*1.16))


def material(name, image):
    mat = bpy.data.materials.new(name)
    g = Nodes(mat.node_tree)
    bsdf = g.make("BsdfPrincipled")
    thin = name.endswith("Blade") or name == "Pikaia"
    rest, base = g.attr("bind_xyz"), g.attr("pigment")
    if name != "Pikaia":
        fine = 0 if name.endswith(("Blade","Root")) else (.47 if name == "Cuticle" else .6)
        detail = pigment(g, image, rest, fine)
        base = g.vec("ADD", base, g.vec("SCALE", detail, g.attr("amount","Fac")))
    coverage = g.attr("coverage","Fac")
    if name in ("LobeBlade", "LobeRoot", "Cuticle"):
        phase = g.attr("phase", "Fac")
        if name == "Cuticle":
            stripe = g.math("COSINE", phase, 0)
        else:
            stripe = g.math("POWER", g.math("SINE", phase, 0), 12)
            coverage = g.math("ADD", coverage, g.math("MULTIPLY", stripe, .15))
        base = g.vec("ADD", base, g.math("MULTIPLY", stripe, g.attr("weight","Fac")))
    rgb = g.gamma(g.vec("MAXIMUM", base, (.01,)*3), 2.2)
    g.plug(bsdf, "Base Color", rgb)
    g.plug(bsdf, "Roughness", .23 if name == "Eye" else .38 if thin else .34)
    g.plug(bsdf, "IOR", 1.38)
    grain = g.make("TexNoise")
    g.plug(grain, "Vector", rest)
    g.plug(grain, "Scale", 5200 if name == "Eye" else 1750)
    g.plug(grain, "Detail", 2)
    bump = g.make("Bump")
    g.plug(bump, "Height", grain.outputs["Fac"])
    g.plug(bump, "Distance", .000025 if name == "Eye" else .000064)
    g.plug(bump, "Strength", .32)
    g.plug(bsdf, "Normal", bump.outputs[0])
    shader = bsdf.outputs[0]
    if thin:
        # The transmitted diffuse component lights the membrane from behind.
        # Straight-through rays also reach overlapping lobes and the background.
        diffuse = g.make("BsdfTranslucent")
        g.plug(diffuse, "Color", rgb)
        mix = g.make("MixShader")
        g.plug(mix, 0, .38)
        g.plug(mix, 1, shader)
        g.plug(mix, 2, diffuse.outputs[0])
        film = g.make("MixShader")
        g.plug(film, 0, coverage)
        g.plug(film, 1, g.make("BsdfTransparent").outputs[0])
        g.plug(film, 2, mix.outputs[0])
        shader = film.outputs[0]
    elif name != "Eye":
        g.plug(bsdf, "Subsurface Weight", .24 if name == "Cuticle" else .13)
        g.plug(bsdf, "Subsurface Radius", (1,.76,.52))
        g.plug(bsdf, "Subsurface Scale", .0014)
    g.plug(g.make("OutputMaterial"), "Surface", shader)
    return mat


def verify(mesh, vertices, normals):
    with (out / "specimen-landmarks.csv").open() as src:
        rows = [row for row in csv.DictReader(src)
                if float(row["seconds"]) == config["center_time"][3]]
    if len(rows) != 7 or not config["toward_animated"][3]:
        raise ValueError("Expected one of the three recorded poses")
    ids = {v[0]: i for i, v in enumerate(vertices)}
    pos, normal = 0, 0
    for row in rows:
        i = ids[int(row["vertex"])]
        for j, axis in enumerate("xyz"):
            pos = max(pos, abs(mesh.vertices[i].co[j]-float(row[axis])))
            normal = max(normal, abs(normals[i][j]-float(row["n"+axis])))
    if pos > .000020 or normal > .0005:
        raise ValueError(f"Landmark mismatch: {pos}, {normal}")
    return dict(landmarks=len(rows), position_error_m=pos, input_normal_error=normal)


def specimen():
    data = (out / "mesh.bin").read_bytes()
    record = struct.Struct("<I17f")
    split = config["vertices"] * record.size
    if len(data) != split + config["faces"]*16:
        raise ValueError("Unexpected mesh size")
    vertices = list(record.iter_unpack(data[:split]))
    faces = list(struct.iter_unpack("<4I", data[split:]))
    names = {int(k): v for k,v in config["materials"].items()}
    slots = {k:i for i,k in enumerate(names)}
    assigned = [None]*len(vertices)
    for a,b,c,key in faces:
        for i in (a,b,c):
            if assigned[i] not in (None,names[key]):
                raise ValueError("Expected split material boundaries")
            assigned[i] = names[key]

    mesh = bpy.data.meshes.new("Anomalocaris canadensis")
    mesh.from_pydata([v[1:4] for v in vertices], [], [f[:3] for f in faces])
    image = bpy.data.images.load(str(out / "asase_cuticle.png"))
    image.colorspace_settings.name = "Non-Color"
    for name in names.values():
        mesh.materials.append(material(name, image))
    mesh.polygons.foreach_set("material_index", array("i", (slots[f[3]] for f in faces)))
    mesh.polygons.foreach_set("use_smooth", [True]*len(faces))
    if mesh.validate():
        raise ValueError("Blender repaired the exported topology")
    normals = [v[4:7] for v in vertices]
    mesh.normals_split_custom_set_from_vertices(normals)
    fields = [surface(name, v[13:16], v[16], v[17], v[8])
              for v,name in zip(vertices,assigned)]
    for name,values in (("bind_xyz", (v[7:10] for v in vertices)),
                        ("bind_normal", (v[10:13] for v in vertices)),
                        ("pigment", (field[0] for field in fields))):
        attr = mesh.attributes.new(name, "FLOAT_VECTOR", "POINT")
        attr.data.foreach_set("vector", array("f", (x for vec in values for x in vec)))
    for i,name in enumerate(("amount","coverage","phase","weight"),1):
        attr = mesh.attributes.new(name, "FLOAT", "POINT")
        attr.data.foreach_set("value", array("f", (field[i] for field in fields)))
    mesh.update()
    scene.collection.objects.link(bpy.data.objects.new(mesh.name, mesh))
    return dict(vertices=len(vertices), faces=len(faces), **verify(mesh, vertices, normals))


def studio():
    # Keep the key direction. Use the world for fill and a pale card for bounce.
    bpy.ops.object.light_add(type="SUN")
    sun = bpy.context.object
    sun.rotation_euler = (-Vector(config["light"])).to_track_quat("-Z","Y").to_euler()
    sun.data.energy, sun.data.angle = 3.15, .13
    sun.data.color = (1,.95,.87)
    bpy.ops.mesh.primitive_plane_add(size=1.6, location=(0,-.13,0), rotation=(-pi/2,0,0))
    card = bpy.context.object
    card.visible_camera = False
    # The reverse key is below the animal. Keep its direct rays unobstructed.
    card.visible_shadow = False
    white = bpy.data.materials.new("Bounce card")
    white.node_tree.nodes["Principled BSDF"].inputs["Base Color"].default_value = (.69,.63,.55,1)
    card.data.materials.append(white)

    # Match specimenBackdrop separately from the illumination of the animal.
    scene.world = bpy.data.worlds.new("Inspection")
    g = Nodes(scene.world.node_tree)
    window = g.make("TexCoord").outputs["Window"]
    xy = g.split(window)
    uv = g.make("CombineXYZ")
    g.plug(uv, 0, xy[0])
    g.plug(uv, 1, xy[1])
    p = g.vec("MULTIPLY", uv.outputs[0], (width/height,1,0))
    p = g.vec("ADD", p, (.04-.5*width/height,-.59,0))
    glow = g.math("POWER", .02024191, g.vec("DOT_PRODUCT", p, p))
    low, high = ((.755,.747,.721),(.969,.965,.935)) if config["ivory"] else (
        (.043,.057,.071),(.172,.209,.231))
    delta = tuple(b-a for a,b in zip(low,high))
    tone = g.vec("ADD", low, g.vec("SCALE", delta, glow))
    linear = g.gamma(g.vec("SCALE", g.vec("ADD", tone, (.055,)*3), 1/1.055), 2.4)
    mix = g.make("MixRGB")
    g.plug(mix, 0, g.make("LightPath").outputs["Is Camera Ray"])
    g.plug(mix, 1, (.31,.38,.47,1))
    g.plug(mix, 2, linear)
    bg = g.make("Background")
    g.plug(bg, "Color", mix.outputs[0])
    g.plug(g.make("OutputWorld"), "Surface", bg.outputs[0])
    return white.node_tree.nodes["Principled BSDF"].inputs["Base Color"]


def control():
    card_color.default_value = (.008,.008,.008,1)


details = dict(camera_error_px=camera(), **specimen())
card_color = studio()
