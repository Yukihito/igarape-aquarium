// The cutouts write depth like the rest of the street. Coverage lives in
// the sample mask, leaving alpha available for the signed water depth.
constexpr sampler leafSampler(address::clamp_to_edge,filter::linear,mip_filter::linear,
                              lod_clamp(0.,5.));
struct LeafDepth { float4 clip [[position]]; float2 uv; };
vertex LeafDepth leafSunVertex(uint id [[vertex_id]],texture2d<half> wind [[texture(0)]],device const AquaVertex* mesh [[buffer(0)]],
                            constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]]) {
    Surface v=streetPose(mesh[id],poses,f,wind);
    return {float4(shadowPosition(v.world,f),1.),v.uv};
}
vertex LeafDepth wideVertex(uint id [[vertex_id]],texture2d<half> wind [[texture(0)]],
                            device const AquaVertex* mesh [[buffer(0)]],
                            constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]]) {
    Surface v=streetPose(mesh[id],poses,f,wind);
    return {float4(widePosition(v.world,f),1.),v.uv};
}
fragment void leafShadow(LeafDepth v [[stage_in]],texture2d<float> atlas [[texture(1)]]) {
    if(atlas.sample(leafSampler,v.uv).a<.51)discard_fragment();
}
// Preserve the mist that hides the ends of the pavement, but keep the
// treetops and the cables in front of the white blocks in the same air.
float morningHaze(float3 p,constant AquaFrame& f){
    float d=distance(p,f.eyeTime.xyz);
    float mist=.32*smoothstep(8.,74.,d);
    float air=.42*smoothstep(8.,132.,d);
    float street=mix(mist,air,smoothstep(.0,4.5,p.y));
    return mix(street,.74,smoothstep(115.,335.,d));
}
// Match the chroma of the roadside blades and the cutouts behind them
// before adding the light specific to each representation.
float3 foliageTint(float3 c){
    return mix(c,float3(surfaceLuma(c)),.21);
}
float3 foliage(Surface v,float4 leaf,constant AquaFrame& f,depth2d<float> shadow STREET_SUN){
    float3 p=v.world;
    float direct=saturate(dot(normalize(v.normal),f.light.xyz));
    float occlusion=shade(p,float3(0,1,0),false,shadow,f SUN_ARG);
    float rise=1.-fract(v.uv.y*4.);
    float3 c=foliageTint(leaf.rgb*v.tint);
    c*=float3(.93,.92,1.03)*(.62+.22*direct+.27*rise);
    c+=float3(.045,.059,.083);
    c*=mix(float3(1.),float3(.53,.61,.74),occlusion*.83);
    return mix(c,float3(.81,.88,.955),morningHaze(p,f));
}
struct LeafSamples { float4 color [[color(0)]]; uint mask [[sample_mask]]; };
fragment LeafSamples leafWorld(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                   depth2d<float> wideSun [[texture(28)]],depth2d<float> shadow [[texture(0)]],texture2d<float> atlas [[texture(1)]]){
    float4 leaf=atlas.sample(leafSampler,v.uv);
    if(leaf.a<.32)discard_fragment();
    return {float4(foliage(v,leaf,f,shadow SUN_ARG),v.world.y),leaf.a<.67?0x5u:0xfu};
}
fragment float4 leafMirror(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                   depth2d<float> wideSun [[texture(28)]],depth2d<float> shadow [[texture(0)]],texture2d<float> atlas [[texture(1)]]){
    float4 leaf=atlas.sample(leafSampler,v.uv);
    if(leaf.a<.49)discard_fragment();
    return float4(foliage(v,leaf,f,shadow SUN_ARG),1.);
}
