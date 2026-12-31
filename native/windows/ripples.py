"""Share the street's wind, contact and optical models with Metal."""
import re
from environment import region, adapt


def ripples(street):
    def take(start, end):
        return region(street, start, end)

    # Sampling with coord::pixel in Metal needs normalized coordinates in SM5.
    wind = (take("struct Bank {", "kernel void plantWind")
            + take("float firstGust(", "static_assert(AquaPacketsPerGust")
            + take("WindSurface windWaves(", "kernel void waveField")
            + take("float4 interpolateWind(", "// Feather the outer"))
    wind = wind.replace("float2(line.get_width(),line.get_height())", "mapSize(line)")
    wind = wind.replace("line.sample(s,center+p*100.,level(0.))",
                        "line.SampleLevel(waterSampler,.5+p*100./mapSize(line),0)")
    wind = wind.replace("float(field.get_width())", "mapSize(field).x")
    wind = re.sub(r"field\.sample\((?:s|tap),(.*?)\)\)",
                  r"pixelTap(field,\1))", wind)
    wind = wind.replace("thread WindSurface&", "inout WindSurface").replace("thread Gust&", "out Gust")
    wind = wind.replace("out Gust g){", "out Gust g){\n    g=(Gust)0;")
    wind = wind.replace("g={age,", "Gust value={age,").replace("shear),patch};", "shear),patch}; g=value;")
    wind = wind.replace("constant AquaWindPacket* packets=table+index*AquaPacketsPerGust;",
                        "int base=index*AquaPacketsPerGust;")
    wind = wind.replace("packets[", "waveTable[base+")
    wind = re.sub(r",\s*constant AquaWindPacket\* (?:table|packets)", "", wind)
    wind = wind.replace(",line,packets,", ",line,")
    plants = take("    float2 p=uv*windSpan;", "    field.write(")
    packets = take("    float id=firstGust(", "    packets[lane]=")
    bend = take("    if(!shoreWind(k))", "\n}\n\nvertex float4 sunVertex")
    bend = bend.replace("wind.sample(s,.5+anchor/windSpan,level(0.))",
                        "branches.SampleLevel(waterSampler,.5+anchor/windSpan,0)")

    contacts = take("float3 ring(", "// Invert project()")
    contacts = re.sub(r"static_assert.*?;", "", contacts)
    contacts = contacts.replace("constant AquaWake& w=wakes[animal];", "AquaWake w=wakes[animal];")
    contacts = contacts.replace("constant AquaWake&", "AquaWake").replace("ctz(", "firstbitlow(")
    contacts = re.sub(r"constant AquaWaves& steps,\s*constant AquaWake \*wakes,", "", contacts)
    contacts = contacts.replace("feet", "footfalls")
    sparkle = take("float sunGlints(", "fragment float4 water(")
    sparkle = sparkle.replace(".sample_compare(test,", ".SampleCmpLevelZero(pcf,")
    optics = take("    if(scene.a<0. && dir.y<-.001)", "    }else{\n        float2 uv=skylineRefraction")
    optics = optics.replace("steps,wakes,line", "shoreMap").replace("slope,line,packets,", "slopes,shoreMap,")
    optics = optics.replace("in.uv", "s.uv").replace("f,a,b,", "f,dawn,nextSky,")
    optics = optics.replace("sunMap);", "shadow);")
    optics = optics.replace("world.sample(samp,bent)", "sceneColor.SampleLevel(waterSampler,bent,0)")
    # Defocus and exposure belong to the lens pass in stage 6.
    optics = region(optics, "    if(scene.a", "        // The mirror") + """
        float4 detail=mirror.SampleGrad(edgeSampler,uv,dfdx(uv),dfdy(uv));
""" + optics[optics.index("        float3 env="):]
    optics = re.sub(r"float3 bottom=focusDetail.*?;", "float3 bottom=below.a<0.?below.rgb:scene.rgb;", optics)
    # Emit complete blocks. Fail at build time if a source boundary drifts.
    optics += "    }"
    for key, block in [("g=value;", wind), ("waveTable[base+", wind), ("pixelTap(", wind),
                       ("branches.SampleLevel", bend), ("float3 bottom=below.a", optics)]:
        if key not in block:
            raise ValueError(f"Review water shader conversion at {key}")
    return {name: adapt(src.replace("#pragma unroll", "[unroll]"))
            for name, src in [("WIND", wind), ("PLANTS", plants), ("PACKETS", packets),
                              ("BEND", bend), ("CONTACTS", contacts), ("GLINT", sparkle),
                              ("OPTICS", optics)]}
