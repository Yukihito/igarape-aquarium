"""Emit HLSL buffer declarations and assemble the remaining street passes."""
import re
import sys
from pathlib import Path

# Isolated Python omits the script directory. Add only our helpers after the stdlib.
sys.path.append(str(Path(__file__).resolve().parent))
import bindings as layout
import resources as r
from packets import declarations
from environment import environment
from ripples import ripples
from bed import bed
from lens import lens


def assemble(template, *groups):
    """Each named slot must have exactly one provider and one use."""
    filled = set()
    for group in groups:
        for key, code in group.items():
            marker = "// @" + key + "\n"
            if key in filled or template.count(marker) != 1:
                raise ValueError(f"Expected one shader slot for {key}")
            filled.add(key)
            template = template.replace(marker, code + "\n")
    missing = re.search(r"// @(\w+)", template)
    if missing:
        raise ValueError(f"Unfilled shader slot {missing[1]}")
    return template


def ray_sources(out, win, registers):
    # One register inventory for both compilers. FXC sees only the pose entry.
    def views(*rows):
        return "".join(f"{kind} {alias} : register({registers[key]});\n"
                       for key, alias, kind in rows)

    limits = registers["CameraSize"]
    transform = views(("mesh","sourceVertices","StructuredBuffer<AquaVertex>"),
                      ("faces","movingIds","StructuredBuffer<uint>"),
                      ("hits","posedVertices","RWStructuredBuffer<float3>"))
    transform += f"cbuffer PoseRange : register({limits}) {{ uint movingCount, animalStart, idStart; }}\n"
    transform += (win/"pose_rays.hlsl").read_text()
    (out/"pose_rays.inc").write_text('R"(\n'+transform+')"\n')

    primary = views(*[(key,key,kind) for key,reg,kind,_ in r.RAY if reg.startswith("t")])
    primary += views(("leavesMap","atlas","Texture2D<float4>"), ("waterSampler","linearEdge","SamplerState"))
    primary += views(*[(key,key,kind) for key,_,kind,_ in r.RAY if key=="hits"])
    primary += f"cbuffer CameraSize : register({limits}) {{ uint width, height; }}"
    body = assemble((win/"primary.hlsl").read_text(), {"RAY": primary})
    vertex = (win/"bindings.hlsl").read_text().split("struct Surface")[0]
    (out/"primary.hlsl").write_text((out/"model.hlsl").read_text()+vertex+
                                    (win.parents[1]/"assets/shore_projection.h").read_text()+body)


def generate(out):
    native = Path(__file__).resolve().parents[1]
    headers = (native / "gpu.h").read_text() + (native / "scene.h").read_text()
    registers = layout.inventory(r.VIEWS)
    (out / "gpu_bindings.h").write_text(layout.cpp(registers, r.HEAP))
    (out / "gpu_bindings.tsv").write_text(layout.inventory_report())
    bindings, packets = declarations(headers + (native / "windows/packets.h").read_text(), registers)
    bindings += layout.hlsl(r.MODEL + r.MODEL_SAMPLERS)
    packets += "\n#ifndef SCENE_SAMPLES\n#define SCENE_SAMPLES 2\n#endif\n"
    packets += layout.hlsl(r.DRAW[len(r.MODEL):] + r.STREET_SAMPLERS + r.TILE + r.BAKE + r.DOME
                           + r.WIND + r.RESOLVE + r.DIRECT)
    for name, body in [
        ("Bake", "float4 lightTime; uint firstRow; uint bark;"),
        ("Optics", "float focusMix; uint depthOn, adaptOn, detailMask;"),
        ("Meter", "float2 lens; uint fresh; uint readPair;"),
    ]:
        packets += f"cbuffer {name} : register({registers[name]}) {{ {body} }};\n"
    (out / "probe.hlsl").write_text(layout.hlsl((r.PROBE,)))
    water = (native / "windows/ripples.hlsl").read_text()
    bottom = (native / "windows/bed.hlsl").read_text()
    # Include the GPU enum constants even if only a shared header uses them.
    for name, value in re.findall(r"\b(Aqua\w+)\s*=\s*(\d+)", headers):
        bindings = f"#define {name} {value}\n" + bindings

    scenery = assemble(
        (native / "windows/scenery.hlsl").read_text() + "\n" + (native / "windows/lens.hlsl").read_text(),
        {"RIPPLES": water, "BED": bottom},
        lens(), environment(), ripples(), bed(),
    )
    (out / "model.hlsl").write_text(bindings + "\n")
    (out / "street-buffers.hlsl").write_text(packets + "\n")
    (out / "scenery.hlsl").write_text(scenery)
    ray_sources(out, native / "windows", registers)


if __name__ == "__main__":
    generate(Path(sys.argv[1]))
