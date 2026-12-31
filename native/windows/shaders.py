"""Adapt the inspection shaders and emit shared bindings for the street. Keep the deformation and BRDF in one place."""
import re
import sys
from pathlib import Path

# Isolated Python omits the script directory. Add only our helpers after the stdlib.
sys.path.append(str(Path(__file__).resolve().parent))
from packets import declarations

out = Path(sys.argv[1])
assets = Path("assets")
native = Path("native")
headers = (native / "gpu.h").read_text() + (native / "scene.h").read_text()
model, packets = declarations(headers + (native / "windows/packets.h").read_text())
bindings = model + (native / "windows/bindings.hlsl").read_text()
water = (native / "windows/ripples.hlsl").read_text()
bottom = (native / "windows/bed.hlsl").read_text()
street = (assets / "asase.metal").read_text()
for name in sorted(set(re.findall(r"\bAqua\w+", bindings + packets + water + bottom + street))):
    value = re.search(rf"\b{name}\s*=\s*(\d+)", headers)
    if value:
        bindings = f"#define {name} {value[1]}\n" + bindings

def read(name):
    return (assets / (name + ".metal")).read_text()

def replace(src, a, b):
    if a not in src:
        raise ValueError(f"Review Windows shader conversion for {a!r}")
    return src.replace(a, b)

surface = read("animal_surface")
surface = surface[surface.index("vertex Screen"):].replace("vertex Screen", "Screen")
surface = replace(surface, "[[vertex_id]]", ": SV_VertexID")
pose = read("animal_pose")
spec = read("specimen")
# Resource bindings are globals in shader model 5. Pass the palette index
# in place of a pointer and leave dynamic indexing on the constant buffer.
pose = replace(pose, "constant AquaPose *frames", "uint base")
pose = replace(pose, "constant AquaPose& j=frames[bone-1]", "AquaPose j=poses[base+bone-1]")
pose = replace(pose, "poses+joint", "joint")
pose = replace(pose, "constant float4 *nodes=plates.probes[uint(a.animal)-AquaSwimWakes][j];", "")
pose = replace(pose, "nodes[", "plates.probes[uint(a.animal)-AquaSwimWakes][j][")
pose = replace(pose, "if(feet && plates)trilobitePose(p,n,a,pose,*feet,*plates)", "trilobitePose(p,n,a,pose)")
pose = replace(pose, "trunkTangent(a,poses)", "trunkTangent(a)")
spec = replace(spec, "deform(a,poses,f)", "deform(a)")
spec = replace(spec, "trilobitePose(p,n,a,body,feet,plates)", "trilobitePose(p,n,a,body)")
spec = re.sub(r"vertex (\w+) (specimen\w+)\(uint i .*?\)\{",
              lambda m: f"{m[1]} {m[2]}(AquaVertex a)" +
              (" : SV_Position" if m[1] == "float4" else "") + "{", spec, flags=re.S)
spec = replace(spec, "specimenPose(mesh[i],f,poses,feet,plates)", "specimenPose(a)")
spec = re.sub(r"fragment float4 (\w+)\((\w+ \w+) .*?\)\{", r"float4 \1(\2) : SV_Target {", spec, flags=re.S)
spec = re.sub(r"specimenLightPosition\(([^,]+),f\)", r"specimenLightPosition(\1)", spec)
spec = replace(spec, "shadow.get_width()", "2048")
spec = replace(spec, "shadow.sample_compare", "shadow.SampleCmpLevelZero")
src = "\n".join([(out/"animal-materials.metal").read_text(), surface, pose, read("animal_material"), spec])
src = re.sub(r",\s*constant Aqua\w+\s*[*&]\s*\w+(?:=nullptr)?", "", src)
src = replace(src, "trilobiteLimb(p,n,a,pose,feet,plates)", "trilobiteLimb(p,n,a,pose)")
src = re.sub(r"\bfract\(", "frac(", src)
src = re.sub(r"thread (\w+)\s*&\s*", r"inout \1 ", src)
src = re.sub(r"constexpr sampler .*?;", "", src)
src = re.sub(r"\b(pass|filter|linear|point|sample|triangle|texture|matrix|vector)\b", r"local_\1", src)
for a,b in [("constant ", "static const "), ("texture2d<float>", "Texture2D"),
            (".local_sample(", ".Sample("), ("as_type<uint2>", "asuint"),
            ("mix(", "lerp("),  ("dfdx(", "ddx("), ("dfdy(", "ddy("),
            ("float4(0)", "(float4)0"), ("float3(value)", "value.xxx"),
            ("float3(.024)", "((float3).024)")]:
    src = replace(src, a, b)
# Metal constructors take columns. With the same arguments HLSL constructs
# rows, so reverse the operands of mul, including the inverse mount.
for m, vec in [("twist","p.yz"),("twist","n.yz"),("turn","(p.xz-axis)"),("turn","n.xz"),
               ("pitch","p.xy"),("pitch","n.xy"),("roll","p.yz"),("roll","n.yz"),
               ("basis","p"),("basis","n"),("mount","(p-body.center.xyz)"),("mount","n"),
               ("tilt","p"),("tilt","n"),("inv","(v.world-poses[0].center.xyz)"),
               ("inv","v.normal"),("inv","float3(v.trunkAxis)")]:
    src = replace(src, m+"*"+vec, f"mul({vec},{m})")
src = replace(src, "mount*float3x3(forward,up,cross(forward,up))",
              "mul(float3x3(forward,up,cross(forward,up)),mount)")
src = replace(src, "view*float3x3(axis,cross(side,axis),side)", "mul(float3x3(axis,cross(side,axis),side),view)")
# FXC needs a named local for aggregate returns.
for prefix, kind in [("float4(p*", "Screen"), ("p,n", "LimbPose"), ("p+2.", "LimbPose"), ("(float4)0","Surface")]:
    src = re.sub(r"return (\{" + re.escape(prefix) + r".*?\});",
                 r"{ "+kind+r" result=\1; return result; }", src, flags=re.S)
(out/"specimen.hlsl").write_text(bindings+"\n"+src)

# The street keeps the moving world pose. Reuse the exact converted animal
# shaders, cutting before the inspection camera and its stationary mount.
shared, sep, _ = src.partition("float4 specimenBackdrop(")
if not sep or "Surface deform(" not in shared or "float3 radiodontColor(" not in shared:
    raise ValueError("Review the shared animal shader boundary")
ids = (out / "shore-materials.metal").read_text().replace("constant float ", "static const float ")
(out / "street-base.hlsl").write_text(bindings + packets + "\n" + ids + "\n" + shared)

# Make the GPU interfaces explicit and keep shared arithmetic at its source.
from environment import environment
from ripples import ripples
from bed import bed
from lens import lens
scenery = (native / "windows/scenery.hlsl").read_text()
scenery = replace(scenery, "// @RIPPLES", water)
scenery = replace(scenery, "// @BED", bottom)
scenery += "\n" + (native / "windows/lens.hlsl").read_text()
blocks = {**lens(street), **environment(street, read("asase_sky")), **ripples(street), **bed(street)}
for key, source in blocks.items():
    # Match complete placeholders, including when one prefixes another.
    scenery = replace(scenery, "// @" + key + "\n", source + "\n")
(out / "scenery.hlsl").write_text(scenery)
