// 朝の浅瀬. RGB is scene-referred daylight in display-like units. Alpha
// carries height (metres) in the direct view and coverage in the mirror.
// Clip only the reflection pass at the waterline. Metal consumes this
// distance during rasterization, before the Surface fragment inputs.
struct MirrorSurface {
    float4 clip [[position]];
    float3 world,normal,tint,local;
    float2 uv;
    float kind [[flat]];
    half4 restNormalId;
    half compression;
    half3 trunkAxis;
    float cut [[clip_distance]] [1];
};
Surface streetPose(AquaVertex a,constant AquaPose *poses,constant AquaFrame& f,
                   texture2d<half> wind,constant AquaFeet *feet=nullptr,constant AquaPlates *plates=nullptr){
    Surface v=deform(a,poses,f,feet,plates);
    // Static enamel faces carry the signed station number.
    // Static vertices also keep the lateral road coordinate and heights
    // above the verge for edge wear, soil and the pole's texture wrap.
#ifdef BANK_LIGHT
    if(a.material==ShoreCurb || a.material==ShoreBuilding ||
       a.material==ShoreWindow || a.material==ShoreRailing)v.local.xy=a.jawGill;
    if(a.material==ShoreBark)v.trunkAxis.xy=half2(float2(a.jawGill));
#endif
    if(a.material==ShoreBuilding || a.material==ShoreWindow || a.material==ShoreRailing)v.local.z=a.motion;
    if(a.material==ShoreBark)v.local=float3(float2(a.uv),a.motion);
    if(a.material==ShoreEnamel || a.material==ShorePavement)v.local.x=a.motion;
    if(a.material==ShorePavement)v.local.yz=a.jawGill;
    if(a.material==ShoreSoil || a.material==ShorePole || a.material==ShoreSteel || a.material==ShoreManhole)v.local.y=a.motion;
    float k=a.material;
    if(!shoreWind(k))return v;
    float2 anchor=a.jawGill;
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    float4 bend=float4(wind.sample(s,.5+anchor/windSpan,level(0.)));
    return bendPlant(v,a,bend,f.eyeTime.w);
}

vertex float4 sunVertex(uint id [[vertex_id]],texture2d<half> wind [[texture(0)]],device const AquaVertex* mesh [[buffer(0)]],
                        constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]],constant AquaFeet& feet [[buffer(4)]],
        constant AquaPlates& plates [[buffer(5)]]) {
    AquaVertex a=mesh[id];
    // Keep Pikaia in the depth map even though it shares the blended draw.
    if(freeBlade(a.material))return float4(0,0,-1,1);
    float3 q=shadowPosition(streetPose(a,poses,f,wind,&feet,&plates).world,f);
    // The street's 2.4 mm receiver bias can swallow the entire shadow
    // under a wet leaf. Recover 1.6 mm without displacing it laterally.
    if(a.material==ShoreLitter)q.z-=.091*.0016;
    return float4(q,1.);
}
