// @GLINT

RWStructuredBuffer<AquaWindPacket> packetOut : register(u7);
[numthreads(AquaGustSlots*AquaPacketsPerGust,1,1)]
void prepareWind(uint lane:SV_DispatchThreadID){
    packetOut[lane]=windPacket(lane,f.eyeTime.w);
}

// Only one of these passes runs at a time. Each binds its own output at u0.
RWTexture2D<float4> gridOut : register(u0);
RWTexture2D<float4> curvatureOut : register(u1);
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
    if(!waveVisible(p,f))return;
    WindSurface w=windWaves(p,f.eyeTime.w,shoreMap,waveTable,spacing);
    gridOut[id]=float4(w.slope,w.energy);
    curvatureOut[id]=float4(w.curvature,causticGain(p,f.eyeTime.w,w.energy));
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
    return caustic(p,f,pixel,curvature,shoreMap,waveTable);
}
