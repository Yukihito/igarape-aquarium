"""Share the optical model, metering and temporal response with Metal."""
import re
from environment import adapt, region, source


def lens():
    air = source("shafts")
    glare = source("glare")
    lengths = region(air, "float airLength(", "fragment half2 shafts")
    shafts = region(air, "    float3 dir=ray(in.uv,f);\n    float end=airLength", "\n}")
    shafts = shafts.replace("wideSun.sample_compare(cmp,", "wideSun.SampleCmpLevelZero(pcf,")
    shafts = shafts.replace("f,a,b)", "f,dawn,nextSky)").replace("sceneZ.sample(nearest,in.uv)", "sceneZ.SampleLevel(nearestLens,in.uv,0)")
    scatter = region(air, "float shaftLight(") + glare[:glare.index("kernel void extractSun")]
    scatter = scatter.replace("air.sample(s,(floor(p)+offset+.5)/size).rg", "air.SampleLevel(nearestLens,(floor(p)+offset+.5)/size,0).rg")
    # MSL builds a matrix from columns. The HLSL constructor takes rows.
    sun = region(glare, "    float3 d=sunBasis(", "    out.write")
    sun = sun.replace("sunBasis(f.light.xyz)*float3(xy,1.)", "mul(float3(xy,1.),sunBasis(f.light.xyz))")
    sun = sun.replace("world.sample(s,uv+offset*texel,level(0))", "sceneColor.SampleLevel(darkBorder,uv+offset*texel,0)")
    sun = sun.replace("world.", "sceneColor.")
    optical = region(glare, "float sunLobe(") + source("grain")
    optical = optical.replace("float(glow.get_width(mip))", "(mapSize(glow).x/float(1<<mip))")
    optical = optical.replace("glow.sample(s,uv+offset*radius,level(mip))", "glow.SampleLevel(darkBorder,uv+offset*radius,mip)")
    optical = optical.replace("world.sample(s,q,level(0.))", "world.SampleLevel(waterSampler,q,0)")
    meter = region(source("adaptation"), "    float2 sum=0.;\n    for(uint i=id;i<2048", "\n}")
    meter = meter.replace("world.sample(s,uv,level(0.))", "sceneColor.SampleLevel(waterSampler,uv,0)")
    meter = meter.replace("mirror.sample(s,uv,level(0.))", "mirror.SampleLevel(waterSampler,uv,0)")
    meter = meter.replace("sceneZ.sample(point,uv,level(0.))", "sceneZ.SampleLevel(nearestLens,uv,0)")
    meter = meter.replace("threadgroup_barrier(mem_flags::mem_threadgroup)", "GroupMemoryBarrierWithGroupSync()")
    focus = source("focus")
    focus = focus.replace("sceneZ.gather(nearest,", "sceneZ.GatherRed(nearestLens,")
    focus = focus.replace("float2(sceneZ.get_width(),sceneZ.get_height())", "mapSize(sceneColor)")
    focus = focus.replace("image.sample(s,uv,gradient2d(dx,dy))", "image.SampleGrad(edgeSampler,uv,dx,dy)")
    focus = re.sub(r"image.sample\(s,(uv[+-][de])\)", r"image.SampleLevel(waterSampler,\1,0)", focus)
    composite = region(source("water"), "        float2 uv=skylineRefraction(", "\n}")
    composite = "    else {\n" + composite
    composite = composite.replace("dir*sunBasis(f.light.xyz)", "mul(sunBasis(f.light.xyz),dir)")
    composite = composite.replace("world.sample(samp,uv,level(0.))", "world.SampleLevel(waterSampler,uv,0)")
    composite = composite.replace("world.sample(samp,in.uv+delta)", "world.SampleLevel(waterSampler,in.uv+delta,0)")
    composite = composite.replace("f,world,a,b)", "f,world,dawn,nextSky)").replace("world", "sceneColor")
    composite = composite.replace("float3(dot(c,float3(.22,.7,.08)))", "dot(c,float3(.22,.7,.08)).xxx")
    composite = composite.replace("copysign(radius,error)", "error<0.?-radius:radius")
    composite = composite.replace("finishFrame(c,uint2(in.clip.xy),f)", "unblurred(c,uint2(in.clip.xy))")
    composite = composite.replace(".00365*sceneColor.get_height()", ".00365*filmSize(sceneColor).y")
    develop = region(source("develop"), "    uint2 pixel=uint2(in.clip.xy);\n    half4 center=", "\n}")
    develop = develop.replace("image.read(pixel)", "filmPixel(pixel)")
    develop = develop.replace("float2(image.get_width(),image.get_height())", "filmSize(image)")
    develop = develop.replace("image.sample(s,in.uv+step*d,level(0.))", "image.SampleLevel(waterSampler,in.uv+step*d,0)")
    develop = develop.replace("image", "lensImage").replace("[]=", "[4]=")
    develop = re.sub(r"(?<=[\d.])h\b", "", develop)

    def convert(src):
        src = src.replace("in.uv", "v.uv").replace("in.clip", "v.clip")
        src = re.sub(r"float2\((\w+).get_width\(\),\1.get_height\(\)\)", r"mapSize(\1)", src)
        src = src.replace("sceneColor.get_height()", "mapSize(sceneColor).y")
        return adapt(src)

    return {key: convert(src) for key, src in [
        ("AIR_LENGTH", lengths), ("SHAFTS", shafts), ("SCATTER", scatter),
        ("EXTRACT", sun), ("OPTICAL", optical), ("METER", meter), ("FOCUS", focus),
        ("COMPOSITE", composite), ("DEVELOP", develop)]}
