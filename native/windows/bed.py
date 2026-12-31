"""Port the shared lighting and sediment expressions, keeping the D3D
resource interfaces and per-instance vertex layouts explicit in bed.hlsl."""
import re
from environment import region, adapt


def bed(street):
    def take(first, end):
        return region(street, first, end)

    film = (take("constant float filmExtent", "struct MembraneVertex")
            + take("float filmTransmission(", "vertex MirrorSurface mirrorVertex"))
    film = film.replace("constant AquaSwimmerShadow&", "AquaSwimmerShadow")
    film = film.replace("constant AquaSwimmerShadow *swimmers,", "")
    film = film.replace("thread float& shadow", "inout float shadow")
    film = film.replace("film.sample(tap,", "film.SampleLevel(waterSampler,").replace("level(0)", "0")
    # 'tile' is a sampler name in the scenery conversion.
    film = re.sub(r"\btile\b", "swimmerIndex", film)
    film_vs = take("    float4 center=poses[uint(a.animal)]", "    return {float4(uv*float2")
    film_ps = take("    float tau=.29*lobePath", "\n}")

    probes = take("float3 incidentCube(", "#endif")
    probes = probes.replace("probes.sample(linearCube,coord,level(0.))", "probes.SampleLevel(waterSampler,coord,0)")
    fill = take("    if(probeOn &&", "#endif").replace("probeOn &&", "(detailMask&2)==0 &&")
    animals = take("    }else if(trilobitePart(v))", "#ifdef BANK_LIGHT")
    animals = animals.replace("    }else if(", "    if(", 1).replace("pigmentMap", "pigment")

    plume = take("    uint group=instance/", "    return {clip,uv,sun,surface,")
    plume = plume.replace("constant AquaPlume&", "AquaPlume")
    plume = re.sub(r"\bout\b", "lateral", plume)
    plume = plume.replace("return {float4(0.,0.,-1.,1.),0.,0.,0.,0.};", "return hiddenMote();")
    dust = take("    half edge=half(saturate(1.-dot(v.uv", "\n}")
    dust = re.sub(r"(?<=\d)h\b", "", dust)
    dust = dust.replace("field.sample(volumeSampler,v.pattern)", "cloudField.SampleLevel(volumeSampler,v.pattern,0)")
    dust = dust.replace("swimmers,film,", "membraneMap,")

    prints = take("constant float printScale", "vertex PrintVertex")
    imprint = take("    AquaImprint m=marks[id];", "    return {float4(clip,0.,1.),1.95")
    imprint = imprint.replace("return {float4(-2.,-2.,0.,1.),float2(0.),0.};", "return (PrintVertex)0;")
    pit = take("    float2 p=v.claw;", "\n}")
    sand = take("float3 trackedSand(", "#ifdef BANK_LIGHT").replace("constant float4 *patches,", "")
    sand = re.sub(r"tracks\.sample\(tap,([^)]+)\)", r"pixelTap(tracks,\1)", sand)
    return {name: adapt(src) for name, src in [
        ("FILM", film), ("FILM_VS", film_vs), ("FILM_PS", film_ps),
        ("PROBES", probes), ("FILL", fill), ("ANIMALS", animals),
        ("PLUME", plume), ("DUST", dust), ("PRINTS", prints), ("IMPRINT", imprint),
        ("PIT", pit), ("SAND", sand)]}
