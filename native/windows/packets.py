"""Translate only flat GPU field declarations. Missing or new syntax must fail the build."""
import re


def declarations(headers, registers):
    source = re.sub(r"//[^\n]*", "", headers)
    fields = dict(reversed(pair) for pair in re.findall(r"typedef\s+struct\s*\{([^{}]*)\}\s*(\w+)\s*;", source))
    fields.update(re.findall(r"struct\s+(\w+)\s*\{([^{}]*)\}\s*;", source))

    def body(name):
        lines = []
        for line in fields[name].strip().removesuffix(";").split(";"):
            kind, names = line.split(None, 1)
            if not re.fullmatch(r"float|Aqua\w+", kind):
                raise ValueError(f"Unsupported field type in {name}: {kind}")
            kind = kind.replace("AquaFloat", "float")
            for member in names.split(","):
                member = member.strip()
                if not re.fullmatch(r"\w+(?:\[\w+\])*", member):
                    raise ValueError(f"Unsupported field in {name}: {member}")
                if name == "AquaModelDraw" and member == "frame":
                    member = "f"
                lines.append(f"    {kind} {member};")
        return "\n".join(lines)

    def structs(names):
        return "".join(f"struct {name} {{\n{body(name)}\n}};\n" for name in names.split())

    def buffer(name, host):
        return f"cbuffer {name} : register({registers[name]}) {{\n{body(host)}\n}};\n"

    model = structs("AquaFrame AquaPose AquaFeet AquaPlates") + buffer("Model", "AquaModelDraw")
    street = structs("AquaWaves AquaWake AquaWindPacket AquaSwimmerShadow AquaPlume AquaImprint AquaSiltCloud")
    street += buffer("Contacts", "ContactFrame") + buffer("Bed", "BedFrame")
    return model, street
