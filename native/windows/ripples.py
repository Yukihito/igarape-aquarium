"""Adapt only the surface optics. Wind and contact waves compile directly."""
from environment import region, adapt


def ripples(street):
    def take(start, end):
        return region(street, start, end)

    sparkle = take("float sunGlints(", "fragment float4 water(")
    sparkle = sparkle.replace(".sample_compare(test,", ".SampleCmpLevelZero(pcf,")
    optics = take("    if(scene.a<0. && dir.y<-.001)", "    }else{\n        float2 uv=skylineRefraction")
    optics = optics.replace("steps,wakes,line", "shoreMap").replace("slope,line,packets,", "slopes,shoreMap,waveTable,")
    optics = optics.replace("in.uv", "v.uv").replace("f,a,b,", "f,dawn,nextSky,")
    optics = optics.replace("sunMap);", "shadow);")
    optics = optics.replace("world.sample(samp,bent)", "sceneColor.SampleLevel(waterSampler,bent,0)")
    optics = optics.replace("focusDetail(world,", "focusDetail(sceneColor,")
    # Emit complete blocks. Fail at build time if a source boundary drifts.
    optics += "    }"
    if "float3 bottom=focusDetail(" not in optics:
        raise ValueError("Review water shader conversion at focusDetail")
    return {"GLINT": adapt(sparkle), "OPTICS": adapt(optics)}
