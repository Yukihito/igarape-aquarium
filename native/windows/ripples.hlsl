// The contact cbuffer contains only the two fields between model and shadows.
struct AquaWaves {
    float4 trains[AquaWaveCount], ring, splashes[AquaSplashes];
};
struct AquaWake {
    float4 body, axis, arcs[AquaWakeArcs], rays[AquaWakeArcs];
};
struct AquaWindPacket {
    float2 direction;
    float k, phase;
    float2 rotation;
    float angle, change;
};
cbuffer Contacts : register(b2) { AquaWaves steps; AquaWake wakes[AquaSwimWakes]; };
Texture2D mirror : register(t25);
Texture2D branches : register(t26);
Texture2D slopes : register(t27);
Texture2D curvature : register(t28);
Texture2D shoreMap : register(t29);
StructuredBuffer<AquaWindPacket> waveTable : register(t30);
Texture2D mirrorSource : register(t31);
SamplerState waterSampler : register(s5);
static const float2 windSpan=float2(32.,48.);
float4 pixelTap(Texture2D tex,float2 p){
    return tex.SampleLevel(waterSampler,p/mapSize(tex),0);
}
// @WIND
// @CONTACTS
// @GLINT

RWStructuredBuffer<AquaWindPacket> packetOut : register(u7);
[numthreads(AquaGustSlots*AquaPacketsPerGust,1,1)]
void prepareWind(uint lane:SV_DispatchThreadID){
    // @PACKETS
    AquaWindPacket value={dir,k,phase,float2(cos(phase),sin(phase)),angle,change};
    packetOut[lane]=value;
}

// Only one of these passes runs at a time. Each binds its own output at u0.
RWTexture2D<float4> gridOut : register(u0);
RWTexture2D<float4> curvatureOut : register(u1);
[numthreads(8,8,1)]
void plantWind(uint2 id:SV_DispatchThreadID){
    uint2 size;
    gridOut.GetDimensions(size.x,size.y);
    float2 uv=(float2(id)+.5)/float2(size)-.5;
    // @PLANTS
    gridOut[id]=edge*float4(grass/max(1.,length(grass)),twig/max(1.,length(twig)));
}
[numthreads(8,8,1)]
void waveField(uint2 id:SV_DispatchThreadID){
    uint2 size;
    gridOut.GetDimensions(size.x,size.y);
    float spacing=gridStep(f);
    float2 p=gridCenter(f)+(float2(id)-.5*float(size.x))*spacing;
    if(!waveVisible(p,f))return;
    WindSurface w=windWaves(p,f.eyeTime.w,shoreMap,spacing);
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
    float k=v.kind;
    // @BEND
}
float focusedLight(float3 p,float pixel){
    return caustic(p,f,pixel,curvature,shoreMap);
}
float4 composeWater(float4 scene,float3 dir,Screen s,Texture2D sceneColor){
    float3 c=scene.rgb;
    // @OPTICS
    return float4(c,1.);
}
