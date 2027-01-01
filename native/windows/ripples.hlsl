// @GLINT

[numthreads(AquaGustSlots*AquaPacketsPerGust,1,1)]
void prepareWind(uint lane:SV_DispatchThreadID){
    packetOut[lane]=windPacket(lane,f.eyeTime.w);
}

// Each dispatch binds its own output at u0. The two grids are independent.
[numthreads(8,8,1)]
void plantWind(uint2 id:SV_DispatchThreadID){
    uint2 size;
    gridOut.GetDimensions(size.x,size.y);
    float2 uv=(float2(id)+.5)/float2(size)-.5;
    gridOut[id]=plantResponse(uv,f.eyeTime.w);
}
[numthreads(8,8,1)]
void waveField(uint2 id:SV_DispatchThreadID){
    uint2 size;
    gridOut.GetDimensions(size.x,size.y);
    float spacing=gridStep(f);
    float2 p=gridCenter(f)+(float2(id)-.5*float(size.x))*spacing;
#if CAUSTIC_MODE == 6 || CAUSTIC_MODE == 1
    if(!waveVisible(p,f))return;
#endif
    WindSurface w=windWaves(p,f.eyeTime.w,shoreMap,waveTable,spacing);
    gridOut[id]=float4(w.slope,w.elevation,w.energy.y);
#if CAUSTIC_MODE == 6 || CAUSTIC_MODE == 1
    curvatureOut[id]=float4(w.curvature,causticGain(p,f.eyeTime.w,w.energy));
#else
    float2 slope=w.slope;
#if CAUSTIC_MODE == 2
    slope=0.;
#elif CAUSTIC_MODE != 3
    slope+=contactWaves(p,f,shoreMap).xy;
#endif
    curvatureOut[id]=lightBeam(slope,waterline(shoreMap,p).x,f);
#endif
}
[numthreads(8,8,1)]
void mirrorMip(uint2 id:SV_DispatchThreadID){
    uint2 size;
    gridOut.GetDimensions(size.x,size.y);
    if(any(id>=size))return;
    gridOut[id]=mirrorSource.SampleLevel(waterSampler,(float2(id)+.5)/float2(size),0);
}

Surface sway(Surface v,AquaVertex a){
    if(!shoreWind(v.kind))return v;
    float4 bend=branches.SampleLevel(waterSampler,.5+a.jawGill/windSpan,0);
    return bendPlant(v,a,bend,f.eyeTime.w);
}
float focusedLight(float3 p,float pixel){
#if CAUSTIC_MODE == 6
    return caustic(p,f,pixel,curvature,shoreMap,waveTable);
#elif CAUSTIC_MODE == 1
    return 0.;
#else
    return refractedLight(p,f,pixel,curvature);
#endif
}

// First-order intersection: sample at the mean plane, then advance
// along the eye ray. Fade near grazing angles where this is ill-conditioned.
float bankElevation(float2 p,float3 view,float4 wake,float4 wind){
    if(!(detailMask & 32u))return 0.;
    float edge=1.-smoothstep(.04,.15,waterline(shoreMap,p).x);
    return edge*smoothstep(.04,.16,-view.y)*clamp(wake.w+wind.z,-.003,.003);
}
