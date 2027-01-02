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
// One optical path for every material. Keep the puddle and its immediate
// surroundings clear. The mirror sees the sky from below the water plane.
float3 morningHaze(float3 color,float3 p,constant AquaFrame& f,bool mirror){
    float3 eye=f.eyeTime.xyz;
    if(mirror)eye.y=-eye.y;
    float3 path=p-eye;
    float d=length(path);
    if(d<=8.)return color;

    // The mean of (1 + h/4)^-2 along a segment is the product of the
    // endpoint factors. Fold the mirror ray at the surface: both parts
    // travel through the thin, moist layer just above the road.
    float a=abs(eye.y),b=max(0.,p.y);
    float moisture=16./((4.+a)*(4.+b));
    if(mirror)moisture*=1.+.5*a*b/max(.001,a+b);

    // A gentle distance ramp keeps the first row clear and lets the
    // skyline recede without a fixed transition between the two.
    float range=d-8.;
    float density=.001+.00337*smoothstep(35.,163.,d)+.00118*moisture;
    float depth=range*smoothstep(0.,23.,range)*density;
    float3 dir=path/d;
    float mu=saturate(dot(dir,f.light.xyz));
    float sunward=mu*mu*mu*mu;
    float3 skylight=mix(float3(.754,.858,.982),float3(.54,.705,.93),saturate(dir.y*2.));
    float3 air=mix(skylight,float3(.955,.951,.93),.30*moisture);
    air+=float3(.32,.202,.077)*sunward;
    // Near the horizon the most distant blocks merge into the pale sky.
    air=mix(air,float3(.96,.965,.973),.57*smoothstep(155.,365.,d));
    return mix(color,air,1.-exp(-depth));
}
// Match the chroma of the roadside blades and the cutouts behind them
// before adding the light specific to each representation.
float3 foliageTint(float3 c){
    return mix(c,float3(surfaceLuma(c)),.21);
}
// The shadow maps already resolve moving sun flecks. Fill only missing
// shade with the porous branch estimate, including beyond the fixed map.
float branchShade(float shadowed,float blocked){
    return max(shadowed,blocked*.82);
}
// Occluded sky leaves some green bounce. Protect sunlit openings where
// the direct beam makes up most of the incident light.
float3 branchFill(float skyBlocked,float shadowed){
    return 1.-float3(.44,.38,.45)*skyBlocked*(.55+.45*shadowed);
}
float3 foliage(Surface v,float4 leaf,constant AquaFrame& f,bool mirror,depth2d<float> shadow STREET_SUN){
    float3 p=v.world;
    if(v.uv.y>.5){
        // Static crowns. Soft skylight survives where the direct ray is blocked.
        float sun=v.local.x, sky=v.local.y;
        float3 c=foliageTint(leaf.rgb*v.tint);
        float rise=1.-fract(v.uv.y*4.);
        float3 ambient=float3(.22,.28,.39)+float3(.24,.26,.28)*sky;
        float3 diffuse=c*ambient+float3(.018,.028,.043)*(.55+.45*sky);
        // The atlas resolves individual leaflets. Thin, lit tips carry
        // yellow-green light through the spray, especially in backlight.
        float back=saturate(dot(normalize(p-f.eyeTime.xyz),f.light.xyz));
        float thin=smoothstep(.44,.84,leaf.g);
        float3 scatter=float3(.35,.36,.12)*thin*thin*(.62+.38*rise)*(.72+.65*back);
        float3 lit=c*float3(.64,.62,.48)*(.72+.28*rise)+scatter;
        // Small pale facets of sky-facing leaves catch the sun. Let
        // these highlights pass through the same defocus as the branches.
        lit+=float3(.44,.43,.35)*smoothstep(.66,.91,leaf.g)*sun;
        return morningHaze(diffuse+lit*sun,p,f,mirror);
    }
    float direct=saturate(dot(normalize(v.normal),f.light.xyz));
    float occlusion=shade(p,float3(0,1,0),false,shadow,f SUN_ARG);
    // The lower left roadside tile contains two rows of broadleaf variants.
    float rows=v.uv.x<.5 && v.uv.y>.25?8.:4.;
    float rise=1.-fract(v.uv.y*rows);
    float3 c=foliageTint(leaf.rgb*v.tint);
    c*=float3(.93,.92,1.03)*(.62+.22*direct+.27*rise);
    c+=float3(.045,.059,.083);
    if(rows==8.){
        float2 blocked=saturate(float2(v.trunkAxis.xy));
        occlusion=branchShade(occlusion,blocked.x);
        c*=branchFill(blocked.y,occlusion);
    }
    c*=mix(float3(1.),float3(.53,.61,.74),occlusion*.83);
    return morningHaze(c,p,f,mirror);
}
struct LeafSamples { float4 color [[color(0)]]; uint mask [[sample_mask]]; };
fragment LeafSamples leafWorld(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                   depth2d<float> wideSun [[texture(28)]],depth2d<float> shadow [[texture(0)]],texture2d<float> atlas [[texture(1)]]){
    float4 leaf=atlas.sample(leafSampler,v.uv);
    if(leaf.a<.32)discard_fragment();
    return {float4(foliage(v,leaf,f,false,shadow SUN_ARG),v.world.y),leaf.a<.67?0x5u:0xfu};
}
fragment float4 leafMirror(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                   depth2d<float> wideSun [[texture(28)]],depth2d<float> shadow [[texture(0)]],texture2d<float> atlas [[texture(1)]]){
    float4 leaf=atlas.sample(leafSampler,v.uv);
    if(leaf.a<.49)discard_fragment();
    return float4(foliage(v,leaf,f,true,shadow SUN_ARG),1.);
}
