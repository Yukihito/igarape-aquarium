"""Emit HLSL buffer declarations and assemble the remaining street passes."""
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
bindings = model
water = (native / "windows/ripples.hlsl").read_text()
bottom = (native / "windows/bed.hlsl").read_text()
street = (assets / "asase.metal").read_text()
# Include the GPU enum constants even if only a shared header uses them.
for name, value in re.findall(r"\b(Aqua\w+)\s*=\s*(\d+)", headers):
    bindings = f"#define {name} {value}\n" + bindings


def replace(src, a, b):
    if a not in src:
        raise ValueError(f"Review Windows shader conversion for {a!r}")
    return src.replace(a, b)

(out / "model.hlsl").write_text(bindings + "\n")
(out / "street-buffers.hlsl").write_text(packets + "\n")

# Make the GPU interfaces explicit and keep shared arithmetic at its source.
from environment import environment
from ripples import ripples
from bed import bed
from lens import lens
scenery = (native / "windows/scenery.hlsl").read_text()
scenery = replace(scenery, "// @RIPPLES", water)
scenery = replace(scenery, "// @BED", bottom)
scenery += "\n" + (native / "windows/lens.hlsl").read_text()
blocks = {**lens(street), **environment(street), **ripples(street), **bed(street)}
for key, source in blocks.items():
    # Match complete placeholders, including when one prefixes another.
    scenery = replace(scenery, "// @" + key + "\n", source + "\n")
(out / "scenery.hlsl").write_text(scenery)
