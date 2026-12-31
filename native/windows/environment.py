"""Import just the shading functions shared with Metal. Resource layout,
dispatch and entry points live in scenery.hlsl. Reject missing boundaries."""
import re


def region(src, first, end):
    start = src.index(first)
    return src[start:src.index(end, start + len(first))]


def adapt(text):
    text = re.sub(r"constexpr sampler .*?;", "", text, flags=re.S)
    text = re.sub(r"\b(half[234]?|constant|constexpr|fract|mix|dfdx|dfdy|M_PI_F)\b",
                  lambda m: {"constant": "static const", "constexpr": "static const",
                             "fract": "frac", "mix": "lerp", "dfdx": "ddx", "dfdy": "ddy",
                             "M_PI_F": "3.14159265"}.get(m[0], m[0].replace("half", "float")), text)
    text = text.replace("static const AquaFrame&", "AquaFrame")
    text = text.replace("depth2d<float>", "Texture2D<float>")
    text = re.sub(r"texture(2d_array|2d|3d)<float>",
                  lambda m: "Texture" + {"2d_array": "2DArray", "2d": "2D", "3d": "3D"}[m[1]], text)
    text = re.sub(r"\b(ink|panes|leafSampler)\b", "edgeSampler", text)
    text = re.sub(r"\b(stoneSampler|microSampler|tile)\b", "groundTile", text)
    text = text.replace(".sample_compare(s,", ".SampleCmpLevelZero(pcf,")
    text = re.sub(r"\.sample\(groundTile,(\w+),(\d),gradient2d\(dx,dy\)\)",
                  r".SampleGrad(groundTile,float3(\1,\2),dx,dy)", text)
    text = text.replace(".sample(groundTile,at,gradient2d(dx,dy))", ".SampleGrad(groundTile,at,dx,dy)")
    text = text.replace(".sample(volumeSampler,", ".SampleLevel(volumeSampler,")
    text = re.sub(r"field\.SampleLevel\(volumeSampler,(.*?)\)\.([rg])",
                  r"field.SampleLevel(volumeSampler,\1,0).\2", text)
    text = re.sub(r"\.sample\(tap,(.*?),level\(lod\)\)",r".SampleLevel(edgeSampler,\1,lod)",text)
    text = text.replace("float4 value=bank.sample", "if(detailMask&1)return 0.; float4 value=bank.sample")
    text = text.replace("bank.sample(s,xy/float2(bank.get_width(),bank.get_height()),level(0.))",
                        "bank.SampleLevel(edgeSampler,xy/mapSize(bank),0.)")
    text = text.replace("dome.sample(s,", "dome.Sample(edgeSampler,")
    text = text.replace(".sample(", ".Sample(")
    text = text.replace("map.get_width()", "2048").replace("bank.get_width()", "mapSize(bank).x")
    text = text.replace("micro.get_width()>1", "hasMicro(micro)")
    text = text.replace("float2(bounds.get_width(),bounds.get_height())", "mapSize(bounds)")
    text = text.replace("bounds.read(uint2(cell))", "bounds.Load(int3(cell,0))")
    text = text.replace("float3(surfaceLuma(c))", "surfaceLuma(c).xxx")
    text = re.sub(r"float([234])\((-?[\d.]+)\)",r"((float\1)\2)",text)
    text = text.replace("for(float band : bands){", "[unroll] for(int bi=0;bi<5;bi++){float band=bands[bi];")
    # SM5 has no wave vote. Keep the full formula at transitions so
    # neighbouring pixels agree on derivatives used for mip selection.
    text = re.sub(r"if\(simd_all\([^;]+?\)\)\s*return [^;]+;", "", text)
    text = re.sub(r"\b(line|linear|point|sample|triangle|matrix|vector|pass|filter|plates)\b", r"env_\1", text)
    if any(token in text for token in ("simd_all", ".sample(", ".get_", "[[", "gradient2d", "level(")):
        raise ValueError("Unconverted environment shader input")
    return text


def environment(street, sky):
    def take(first, end):
        return region(street, first, end)

    sky_code = (region(sky, "constant float driftScale", "kernel void makeCloudNoise")
                + region(sky, "float cloudMass(", "kernel void makeDome")
                + sky[sky.index("float4 domeSample("):])
    # Keep authoring in the Metal functions. Only the resource writes differ.
    cloud = region(region(sky, "kernel void makeCloudNoise", "float cloudMass("),
                   "    float broad=", "    out.write(")
    dome = region(sky, "    float r2=dot(uv,uv)", "    out.write(")
    relief = take("    float2 texel=1./float2(size)", "    color.write(")
    crack = take("    float2 xz=(float2(id)+.5-.5*size)", "    bounds.write(")
    functions = [
        sky_code,
        take("float shade(", "kernel void bakeCracks"),
        take("float crack(", "// street::shoreline"),
        take("float3 reliefTile(", "kernel void bakeRelief"),
        take("float3 barkSurface(", "constexpr sampler leafSampler"),
        take("float morningHaze(", "struct LeafSamples"),
        take("float3 forestFloor(", "#ifdef PROBE_LIGHT"),
        take("float3 kerbMoss(", "fragment float4 bakeRoad"),
        take("float3 bounceGain(", "#define BANK_ARGUMENT"),
    ]
    # The street's opaque objects end at the fallen leaves. The animal
    # passes use their own pipelines and the same signed-height contract.
    surface = take("    if(v.kind==ShoreUnderstorey)", "    }else if(trilobitePart(v))")
    bounce = take("    float3 bounce=0.;\n    if(v.kind==ShoreSoil)", "#endif")
    return {name: adapt(code) for name, code in [
        ("FUNCTIONS", "\n".join(functions)), ("CLOUD", cloud), ("DOME", dome),
        ("RELIEF", relief), ("CRACK", crack), ("OBJECTS", surface+"    }\n"),
        ("BOUNCE", bounce.split("\n", 1)[1])]}
