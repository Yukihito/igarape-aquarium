"""Build the two sides of a D3D12 binding from resources.py, offline."""
import re
import resources as r


def inventory(rows):
    by_name = {}
    occupied = set()
    for name, reg, kind, purpose in rows:
        if name in by_name or not purpose or not re.fullmatch(r"[tubs](0|[1-9][0-9]*)", reg):
            raise ValueError(f"Invalid or duplicate view {name}: {reg}")
        expected = {"RaytracingAccelerationStructure": "t", "cbuffer": "b", "SamplerState": "s", "SamplerComparisonState": "s"}.get(kind)
        if not expected:
            if not re.fullmatch(r"(RW)?(StructuredBuffer|Texture2D(MS|Array)?|Texture3D)(<[^>]+>)?", kind):
                raise ValueError(f"Unknown view type {kind}")
            expected = "u" if kind.startswith("RW") else "t"
        if reg[0] != expected:
            raise ValueError(f"Wrong register class for {name}: {reg}")
        if reg in occupied and reg[0] != "u":
            raise ValueError(f"Duplicate shader register {reg}")
        occupied.add(reg)
        by_name[name] = reg
    return by_name


def validate(registers, slots, tables, roots):
    # The device consumes complete tables, including entries unused by an
    # individual shader. Check every instance, not just the first mip.
    if set(slots) - set(registers):
        raise ValueError(f"Missing binding {sorted(set(slots) - set(registers))[0]}")
    if tuple(slots[:len(r.MODEL)]) != r.names(r.MODEL):
        raise ValueError("Specimen views must lead the draw heap")
    if not all(slots.count(name) == r.TILE_LEVELS for name in r.names(r.TILE)):
        raise ValueError("Missing or duplicate tile mip")
    if slots.count("domeOut") != r.SKY_COUNT:
        raise ValueError("Missing or duplicate sky view")
    if slots.count("mirrorSource") != r.MIRROR_LEVELS + r.SUN_LEVELS - 2:
        raise ValueError("Incorrect mip chain length")
    if slots.count("gridOut") != slots.count("mirrorSource") + 2:
        raise ValueError("Missing or duplicate grid output")
    covered = set()
    used = set()
    for root, params in roots.items():
        occupied = set()
        for key in params:
            entries = tables.get(key, (key,))
            if not entries:
                raise ValueError(f"Empty table {key}")
            for name in entries:
                if name not in registers:
                    raise ValueError(f"Missing binding {name}")
                reg = registers[name]
                if reg in occupied:
                    raise ValueError(f"Duplicate register {reg} in {root}")
                occupied.add(reg)
                used.add(name)
                if key in tables and reg[0] not in "tu":
                    raise ValueError(f"Invalid descriptor {name}")
                if key not in tables and name not in r.names(r.DIRECT + r.BUFFERS + r.RAY):
                    raise ValueError(f"Invalid direct binding {name}")
            if key not in tables:
                continue
            storage = [r.PROBE[0]] if root == "probe" else slots
            starts = [i for i, name in enumerate(storage) if name == entries[0]]
            if not starts:
                raise ValueError(f"Unallocated table {key}")
            for i in starts:
                if tuple(storage[i:i + len(entries)]) != entries:
                    raise ValueError(f"Non-contiguous table {key} at {i}")
                if root != "probe":
                    covered.update(range(i, i + len(entries)))
    missing = set(registers) - used - set(r.names(r.SAMPLERS))
    if missing or len(covered) != len(slots):
        raise ValueError(f"Unused bindings {sorted(missing)} or unbound heap slots")
    if set(tables) - set().union(*roots.values()):
        raise ValueError("Unused descriptor table")


def ranges(entries, registers):
    result = []
    for offset, name in enumerate(entries):
        reg = registers[name]
        kind = {"t": "SRV", "u": "UAV"}[reg[0]]
        first = int(reg[1:])
        if result and kind == result[-1][0] and first == result[-1][1] + result[-1][2]:
            result[-1][2] += 1
        else:
            result.append([kind, first, 1, offset])
    return result


def hlsl(rows):
    return "".join(f"{kind} {name} : register({reg});\n" for name, reg, kind, _ in rows)


def root_code(root, params, registers):
    out = [f"namespace {root} {{", "enum : UINT { " + ", ".join(params) + ", count };",
           "inline void setup(D3D12_ROOT_PARAMETER (&p)[count]) {"]
    for key in params:
        ref = f"p[{key}]"
        if key in r.TABLES:
            table = ranges(r.TABLES[key], registers)
            out.append(f"    static constexpr D3D12_DESCRIPTOR_RANGE {key}Ranges[] = {{")
            for kind, base, count, offset in table:
                out.append(f"        {{D3D12_DESCRIPTOR_RANGE_TYPE_{kind}, {count}, {base}, 0, {offset}}},")
            out.append("    };")
            out.append(f"    {ref}.ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;")
            out.append(f"    {ref}.DescriptorTable = {{{len(table)}, {key}Ranges}};")
        elif key in r.CONSTANTS:
            out.append(f"    {ref}.ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;")
            out.append(f"    {ref}.Constants = {{reg::{key}, 0, {r.CONSTANTS[key]}}};")
        else:
            kind = {"b": "CBV", "t": "SRV", "u": "UAV"}[registers[key][0]]
            out.append(f"    {ref}.ParameterType = D3D12_ROOT_PARAMETER_TYPE_{kind};")
            out.append(f"    {ref}.Descriptor.ShaderRegister = reg::{key};")
        if key in r.VISIBILITY:
            out.append(f"    {ref}.ShaderVisibility = D3D12_SHADER_VISIBILITY_{r.VISIBILITY[key]};")
    return out + ["}", "}"]


def inventory_report():
    lines = ["Shader name\tRegister\tHLSL type\tHeap slots\tPurpose"]
    for name, reg, kind, purpose in r.VIEWS:
        slots = [str(i) for i, entry in enumerate(r.HEAP) if entry == name]
        location = ", ".join(slots) or ("probe 0" if name == r.PROBE[0] else "—")
        lines.append("\t".join((name, reg, kind, location, purpose)))
    return "\n".join(lines) + "\n"


def reflection(rows):
    # D3DReflect exposes dimensions for textures. Structured buffers are
    # identified by input type, independent of the reported dimension.
    out = ["struct Binding { const char *name; UINT slot, type, dimension; };",
           "constexpr Binding expected[] = {"]
    for name, reg, kind, _ in rows:
        category = {"b": "CBUFFER", "s": "SAMPLER", "t": "TEXTURE", "u": "UAV_RWTYPED"}[reg[0]]
        dimension = "UNKNOWN"
        if kind == "RaytracingAccelerationStructure":
            category = "RTACCELERATIONSTRUCTURE"
        elif "StructuredBuffer" in kind:
            category = "UAV_RWSTRUCTURED" if reg[0] == "u" else "STRUCTURED"
        elif "Texture" in kind:
            dimension = kind.removeprefix("RW").partition("<")[0].upper()
        out.append(f'    {{"{name}", reg::{name}, D3D_SIT_{category}, D3D_SRV_DIMENSION_{dimension}}},')
    return out + ["};"]


def cpp(registers, slots):
    validate(registers, slots, r.TABLES, r.ROOTS)
    out = ["#pragma once", "namespace gpu {", "namespace reg {"]
    for name, reg in registers.items():
        out.append(f"constexpr UINT {name} = {reg[1:]};")
    out.extend(["}", "namespace view {"])
    for name in dict.fromkeys(slots):
        if name not in ("gridOut", "mirrorSource"):
            out.append(f"constexpr UINT {name} = {slots.index(name)};")
    plants, slopes, *_ = [i for i, name in enumerate(slots) if name == "gridOut"]
    for name, value in {
        "count": len(slots), "drawCount": len(r.DRAW), "specimenCount": len(r.MODEL),
        "tileLevels": r.TILE_LEVELS, "tileStride": len(r.TILE),
        "skyCount": r.SKY_COUNT, "mirrorLevels": r.MIRROR_LEVELS, "sunLevels": r.SUN_LEVELS,
        "plants": plants, "slopesOut": slopes,
    }.items():
        out.append(f"constexpr UINT {name} = {value};")
    out.append("struct Mip { UINT source, output; };")
    pairs = [i for i, name in enumerate(slots) if name == "mirrorSource"]
    for name, indices in (("mirrorMips", pairs[:r.MIRROR_LEVELS-1]), ("sunMips", pairs[r.MIRROR_LEVELS-1:])):
        if any(tuple(slots[i:i+2]) != r.MIP_PAIR for i in indices):
            raise ValueError("Broken mip pair")
        values = ", ".join(f"{{{i}, {i+1}}}" for i in indices)
        out.append(f"constexpr Mip {name}[] = {{{values}}};")
    out.extend(["}", "namespace base {"])
    for name, table in r.TABLES.items():
        if name != "readback" and slots.count(table[0]) == 1:
            out.append(f"constexpr UINT {name} = {slots.index(table[0])};")
    out.append("}")
    for space, names in (("rtv", r.RTV), ("dsv", r.DSV)):
        if len(set(names)) != len(names):
            raise ValueError(f"Duplicate {space} slot")
        out.append("namespace " + space + " { enum : UINT { " + ", ".join(names) + ", count }; }")
    for root, params in r.ROOTS.items():
        out.extend(root_code(root, params, registers))
    out.extend(reflection(r.VIEWS))
    out.append("}")
    return "\n".join(out) + "\n"
