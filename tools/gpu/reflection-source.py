"""Build the DXR pixel stage with the street's shared wind and materials."""
from pathlib import Path
import runpy
import sys

win=Path("native/windows")
lib=runpy.run_path(str(win/"shaders.py"))
r,layout=lib["r"],lib["layout"]
out=Path(sys.argv[1])
headers=Path(sys.argv[2])
stage=sys.argv[3] if len(sys.argv)>3 else "reflection"
assert stage in ("reflection","refraction","underwater","waterside","penumbra","indirect")
assets=Path("assets")
def parts(folder, names):
    return "\n".join((folder/n).read_text() for n in names.split())
regs=layout.inventory(r.VIEWS)
views=layout.hlsl([v for v in r.RAY if v[0] in ("mesh","faces","world")])
views+=f'cbuffer RayCount : register({regs["CameraSize"]}) {{uint raysPerPixel; uint flatSurface;}}'
if stage=="indirect":
    views=views.replace("flatSurface","indirectFlags")
scenery=parts(headers,"scenery.hlsl")
template=parts(win,stage+".hlsl")
if stage == "underwater":
    template=parts(win,"waterline.hlsl")+"\n"+template
if stage in ("underwater", "refraction", "waterside"):
    template=parts(win,"bed_surface.hlsl")+"\n"+template
entry=lib["assemble"](template,{"TRACE_VIEWS":views})
if stage == "waterside":
    # Compile the existing water composite with local reflection queries.
    # Separate generation keeps the released underwater shader reproducible.
    start = "float4 water(Screen v):SV_Target"
    lookup = "float4 detail=reflectionDetail(mirror,uv,reflectionMix);"
    if scenery.count(start) != 1 or scenery.count(lookup) != 1:
        raise ValueError("Review shore reflection composition")
    scenery = "#define RAY_BED 2\n" + scenery.replace(start,entry+"\n"+start)
    scenery = scenery.replace(lookup,lookup+"\n        detail=reflectBank(detail,p,reflected,dir,rise);")
    entry = ""
if stage=="penumbra":
    hook="float amount=roadShade(v.world,n);"
    start="float4 lightRoad(float3 c,Surface v)"
    if scenery.count(hook)!=1 or scenery.count(start)!=1:
        raise ValueError("Review the road receiver and its direct light")
    scenery=scenery.replace(hook,"float amount=sunCoverage(v);").replace(start,entry+"\n"+start)
    entry=""
if stage=="indirect":
    # Replace only the local ambient contribution. Keep the existing
    # direct sun, contact, caustics, and optical post-processing.
    hooks = {
        "Surface creature(AquaVertex a)": entry+"\nSurface creature(AquaVertex a)",
        "indirect=swimmerFill(probes,p,n,c,tissue);":
            "indirect=swimmerFill(probes,p,n,c,tissue)+movingFill(v,n,c,tissue);",
        # Compare the DXR approximation to the original unoccluded bed.
        "    if(v.world.y<0.)bounce-=crawlerLoss(v.world,n,c,bounce);": "",
        "        if(bed)bounce-=crawlerLoss(p,n,c,bounce);": "",
        "    c+=focusedLight(v.world,pixel);":
            "    bounce-=(.22*c+bounce)*shelter(v);\n    c+=focusedLight(v.world,pixel);",
        "        c+=focusedLight(p,pixel);":
            "        if(v.kind==ShoreLitter || v.kind==ShoreStone || v.kind==ShoreGrit)\n"
            "            bounce-=(.22*c+bounce)*shelter(v);\n        c+=focusedLight(p,pixel);",
    }
    for hook,body in hooks.items():
        if scenery.count(hook)!=1:
            raise ValueError("Review ambient term: "+hook)
        scenery=scenery.replace(hook,body)
    entry=""
shader="\n".join([
    "#define TISSUE_TAPS 4\n#define BANK_LIGHT 1\n#define PROBE_LIGHT 1",
    parts(headers,"model.hlsl"),parts(win,"bindings.hlsl"),parts(assets/"shaders","shared.h"),
    parts(headers,"animal-materials.h"),parts(assets/"shaders","noise.h animal_pose.h tissue.h animal_material.h"),
    parts(headers,"street-buffers.hlsl shore-materials.h"),parts(win,"street.hlsl"),
    parts(assets,"shore_projection.h"),
    parts(assets/"shaders","sky.h gust.h plant.h bank.h wind_waves.h contact_waves.h caustics.h crawler_light.h"),
    scenery,entry])
(out/(stage+".hlsl")).write_text(shader)

# The Windows module check runs without DXC or network access. A change in
# shared materials, generated layouts or the embedded programs must be reviewed.
if sys.argv[4:] == ["--check-release"]:
    import hashlib
    if stage not in ("underwater", "waterside"):
        raise ValueError("only the water stages are distributed")
    package = assets / "shore/dxr"
    manifest = "compiler.txt" if stage == "underwater" else "waterside.txt"
    checks = (package / manifest).read_text().splitlines()[1:]
    for line, name in zip(checks, [stage + ".hlsl", "fullscreen.dxil", stage + ".dxil"], strict=True):
        path = (out if name.endswith(".hlsl") else package) / name
        if line.split() != [hashlib.sha256(path.read_bytes()).hexdigest(), name]:
            raise ValueError(f"Review {name} and rebuild the water shader per docs/windows-asase-release.md")
    # Old replays need their original projection and pixel shader pair.
    if stage == "underwater":
        for name, expected in (
            ("underwater-v1.dxil", "386608553412bf6b079626f70810286252c849f5f394d06d226758037f91a791"),
            ("underwater-v2.dxil", "053e7e3a459cde7a5e18db6444809876feda61a8a58d4a3985da00951488a99d"),
            ("underwater-v3.dxil", "2418ce6bc59cb0bee8597a40b612bd02dcd9cb9488e5645a5f9178873d0c3942"),
            ("waterside-v1.dxil", "3977cc6403780566dc7b20b58859130320dd79a0cb178545eb84cf84cfb93dd6"),
            ("underwater-v4.dxil", "e2d14c0e7a1b1b8431dbc45d9477ed7dc5c668522d2845897f903801bbe12afd"),
            ("underwater-v5.dxil", "d255fef1e99602402ed4137ec29023490101de7d803cf156c8e84349ca24b5cb"),
            ("waterside-v2.dxil", "a5e464a160ac67f1ae7a831013461f41e1bacea61eb9ac9c1a170a3bf26cf814"),
            ("waterside-v3.dxil", "661540ef9a67d9dabfda663ec954c3c5b01a56922300f35163d8e5fae8bdcb20"),
        ):
            if hashlib.sha256((package / name).read_bytes()).hexdigest() != expected:
                raise ValueError(f"Incorrect archived water shader: {name}")
    print(f"DXR {stage} source and embedded shaders OK")
