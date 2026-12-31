// Keep the moving camera's pavement out of the much larger, general
// material shader. Both the live surface and the cached one use this light.
float4 illuminateRoad(float3 c,Surface v,constant AquaFrame& f,float pixel,
#ifdef BANK_LIGHT
                      texture2d<half> bank,
#endif
                      constant AquaSwimmerShadow *swimmers,texture2d<half> film,
                      constant float4 *patches,texture2d<half> tracks,
                      depth2d<float> shadow,texture2d<half> curvature,texture2d<float> line,
                      constant AquaWindPacket* packets){
    float3 p=v.world;
    c=trackedSand(c,v,pixel,f.light.xyz,patches,tracks);
    float shadeAmount=shade(p,normalize(v.normal),false,shadow,f);
#ifdef BANK_LIGHT
    float3 bounce=c*groundGain(p.xz,bank)*mix(.34,.48,shadeAmount);
#endif
    c+=caustic(p,f,pixel,curvature,line,packets);
    if(p.y<0.)c*=swimmerLighting(p,f,swimmers,film,true,shadeAmount);
    c*=mix(float3(1.),float3(.51,.575,.665),shadeAmount*.72);
#ifdef BANK_LIGHT
    c+=bounce;
#endif
    return float4(mix(c,float3(.81,.88,.955),morningHaze(p,f)),p.y);
}

fragment float4 liveRoad(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                        BANK_ARGUMENT
                         constant AquaWindPacket* packets [[buffer(7)]],
                         texture2d<float> cracks [[texture(24)]],
                         constant AquaSwimmerShadow *swimmers [[buffer(2)]],texture2d<half> film [[texture(21)]],
                         constant float4 *patches [[buffer(3)]],texture2d<half> tracks [[texture(22)]],
                         depth2d<float> shadow [[texture(0)]],
                         texture2d<half> curvature [[texture(14)]],texture2d<float> line [[texture(15)]],
                         texture2d<float> asphalt [[texture(8)]],texture2d<float> asphaltDetail [[texture(9)]],
                         texture2d<float> silt [[texture(10)]],texture2d<float> siltDetail [[texture(11)]],
                         texture2d<float> humus [[texture(12)]],texture2d<float> soilDetail [[texture(13)]],
                         texture2d_array<half> micro [[texture(27)]]){
    float3 view=normalize(f.eyeTime.xyz-v.world);
    float pixel=max(.00006,length(fwidth(v.world.xz))*.64);
    float3 c=roadMaterial(v,normalize(v.normal),view,f.light.xyz,pixel,cracks,
                          asphalt,asphaltDetail,silt,siltDetail,humus,soilDetail,micro);
    return illuminateRoad(c,v,f,pixel,BANK_ROAD swimmers,film,patches,tracks,shadow,curvature,line,packets);
}

// Match the original MSAA coverage even on the broken edge of a hollow.
fragment float4 litRoad(Surface v [[stage_in]],uint mask [[sample_mask]],
                        BANK_ARGUMENT
                        constant AquaWindPacket* packets [[buffer(7)]],
                        uint face [[primitive_id]],constant AquaFrame& f [[buffer(1)]],
                        constant AquaSwimmerShadow *swimmers [[buffer(2)]],texture2d<half> film [[texture(21)]],
                        constant float4 *patches [[buffer(3)]],texture2d<half> tracks [[texture(22)]],
                        depth2d<float> shadow [[texture(0)]],texture2d_ms<half> road [[texture(19)]],
                        texture2d<half> curvature [[texture(14)]],texture2d<float> line [[texture(15)]]){
    float3 p=v.world;
    // Another face can hide just the first sample at a steep lip.
    // Match the triangle without running the whole shader per sample.
    uint2 xy=uint2(v.clip.xy);
    half4 cached=road.read(xy,ctz(max(mask,1u)));
    // A half stores all integers through 2048 exactly. This tag only
    // distinguishes adjacent folds, not faces across the entire street.
    mask &= mask-1u;
    while(mask && cached.a!=half(face&2047u)){
        cached=road.read(xy,ctz(mask));
        mask &= mask-1u;
    }
    float3 c=float3(cached.rgb);
    float pixel=max(.00006,length(fwidth(p.xz))*.64);
    return illuminateRoad(c,v,f,pixel,BANK_ROAD swimmers,film,patches,tracks,shadow,curvature,line,packets);
}
