"""Adapt only the surface optics. Wind and contact waves compile directly."""
from environment import region, adapt, source


def ripples():
    water = source("water")
    sparkle = region(water, "float sunGlints(", "fragment float4 water(")
    sparkle = sparkle.replace(".sample_compare(test,", ".SampleCmpLevelZero(pcf,")
    optics = region(water, "    if(scene.a<0. && dir.y<-.001)", "    }else{\n        float2 uv=skylineRefraction")
    # Replace the Metal wave sample as a unit, including its normal.
    sample = """float3 wake=contactWaves(p,f,steps,wakes,line);
        float4 wind=windSample(p,f,slope,line,packets,false);
        float2 grad=wind.xy+wake.xy;
        float3 normal=normalize(float3(grad.x,1.,grad.y));"""
    if optics.count(sample) != 1:
        raise ValueError("Review shared water intersection")
    optics = optics.replace(sample, """BankSurface waterHit=sampleBankSurface(p,dir);
        float4 wake=waterHit.wake, wind=waterHit.wind;
        float rise=waterHit.rise;
        float2 grad=waterHit.slope;
        float3 normal=waterHit.normal;""")
    # Project the short path from the surface to nearby concrete into
    # the flat mirror. Rotating the entire eye ray samples the distant sky
    # instead, painting a blue stripe. Keep the full normal for Fresnel,
    # sky radiance, refraction and the local DXR query.
    mirror_ray = "float3 virtualRay=reflected*float3(1,-1,1);"
    if optics.count(mirror_ray) != 1:
        raise ValueError("Review planar mirror projection")
    optics = optics.replace(mirror_ray, mirror_ray + """
        if(waterHit.capillaryHeight>0.){
            float2 waveSlope=wind.xy+wake.xy;
            float3 waveRay=reflect(dir,normalize(float3(waveSlope.x,1.,waveSlope.y)));
            float reach=.015;
            virtualRay=mix(waveRay,reflected,reach/(distance+reach))*float3(1,-1,1);
        }""")
    optics = optics.replace("in.uv", "v.uv").replace("f,a,b,", "f,dawn,nextSky,")
    optics = optics.replace("sunMap SUN_ARG);", "shadow);")
    optics = optics.replace("world.sample(samp,bent)", "sceneColor.SampleLevel(waterSampler,bent,0)")
    optics = optics.replace("focusDetail(world,", "focusDetail(sceneColor,")
    # Emit complete blocks. Fail at build time if a source boundary drifts.
    detail = "float4 detail=reflectionDetail(mirror,uv,reflectionMix);"
    if detail not in optics:
        raise ValueError("Review reflected street composition")
    optics = optics.replace(detail, """
#ifdef RAY_WATER
        float4 raw=mirrorSource.SampleLevel(waterSampler,v.uv,0);
        float4 detail=focusDetail(mirrorSource,v.uv,raw,saturate(.55+reflectionMix));
#else
        float4 detail=reflectionDetail(mirror,uv,reflectionMix);
#endif""")
    start = optics.index("float2 bend=")
    end = optics.index("bottom*=",start)
    optics = optics[:start]+"""
#ifdef RAY_BED
        float4 layer=mirrorSource.Load(int3(v.clip.xy,0));
#if RAY_BED == 2
        // One ray has no MSAA coverage. Estimate the pixel footprint from
        // four half-texel taps only in the submerged image, before glare.
        float2 d=.5/mapSize(mirrorSource);
        float2 e=float2(d.x,-d.y);
        float4 a=mirrorSource.SampleLevel(waterSampler,v.uv+d,0);
        float4 b=mirrorSource.SampleLevel(waterSampler,v.uv-d,0);
        float4 j=mirrorSource.SampleLevel(waterSampler,v.uv+e,0);
        float4 k=mirrorSource.SampleLevel(waterSampler,v.uv-e,0);
        float4 range=max(max(a,b),max(j,k))-min(min(a,b),min(j,k));
        float edge=max(smoothstep(.0005,.004,range.a),
                       smoothstep(.009,.045,max(range.r,max(range.g,range.b))));
        float3 bottom=mix(layer.rgb,.25*(a+b+j+k).rgb,max(focusMix,.90*edge));
#else
        float3 bottom=focusDetail(mirrorSource,v.uv,layer,focusMix).rgb;
#endif
        // Use the newly visible surface for absorption. Preserve the
        // raster shoreline mask and the exposure and lens histories.
        float waterHeight=scene.a;
        scene.a=layer.a;
#else
        float waterHeight=scene.a;
        """+optics[start:end]+"""
#endif
        """+optics[end:]
    optics = optics.replace("smoothstep(.0,.0015,-scene.a)", "smoothstep(.0,.0015,-waterHeight)")
    # Keep the original surface mix, glints and lens. Replace only the
    # submerged segment, ending at the same sample as the visible bottom.
    start = optics.index("float depth=max(0.,-scene.a")
    stop = optics.index("float height=below.a", start)
    end = optics.index("float3 color=mix(submerged", stop)
    optics = optics[:start] + """
#ifdef RAY_BED
        float height=scene.a;
#else
        float height=below.a<0.?below.a:scene.a;
#endif
#if SCATTER_MODE && SCATTER_MODE != 6
        float3 submerged=waterColumn(bottom,p,dir,normal,-height);
#else
        """ + optics[start:stop] + """
#if !SCATTER_MODE
        submerged=suspendedLight(submerged,p,dir,normal,-height,f);
#endif
#endif
        """ + optics[end:]
    optics += "    }"
    if "float3 bottom=focusDetail(" not in optics:
        raise ValueError("Review water shader conversion at focusDetail")
    return {"SUSPENSION": source("suspension"), "GLINT": adapt(sparkle), "OPTICS": adapt(optics)}
