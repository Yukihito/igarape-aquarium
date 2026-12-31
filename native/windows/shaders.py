"""Emit HLSL buffer declarations and assemble the remaining street passes."""
import re
import sys
from pathlib import Path

# Isolated Python omits the script directory. Add only our helpers after the stdlib.
sys.path.append(str(Path(__file__).resolve().parent))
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


def generate(out):
    native = Path(__file__).resolve().parents[1]
    headers = (native / "gpu.h").read_text() + (native / "scene.h").read_text()
    bindings, packets = declarations(headers + (native / "windows/packets.h").read_text())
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


if __name__ == "__main__":
    generate(Path(sys.argv[1]))
