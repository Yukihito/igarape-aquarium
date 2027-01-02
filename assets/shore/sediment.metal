// A handful of translucent eddies carry fine sediment. Heavier grains
// follow shorter, lower arcs. Seeds and positions are fixed at emission.
struct SiltVertex {
    float4 clip [[position]];
    float2 uv;
    float3 sun,world;
    half4 color [[flat]];
    float3 pattern;
};
vertex SiltVertex siltVertex(uint corner [[vertex_id]],uint instance [[instance_id]],
                             constant AquaFrame& f [[buffer(1)]],
                             constant AquaPlume *plumes [[buffer(3)]]) {
    uint group=instance/AquaMotesPerSite;
    constant AquaPlume& plume=plumes[group/4];
    uint site=group%4, mote=instance%AquaMotesPerSite;
    float load=plume.load[site];
    float2 seed=float2(site*AquaMotesPerSite+mote,plume.axis.z);
    float3 r=random3(seed), v=random3(seed+float2(263,31));
    float3 w=random3(seed+float2(519,213));
    bool grain=mote>=9;
    float burst=plume.axis.w;
    float age=plume.origin.w-.163*w.y;
    float life=grain ? .30+.56*r.y+.24*burst : 1.34+1.44*r.y+.35*burst;
    if(load<.012 || age<=0. || age>=life)
        return {float4(0.,0.,-1.,1.),0.,0.,0.,0.};
    float u=age/life;
    float strength=min(1.4,load);
    float size=plume.origin.z;
    float2 along=plume.axis.xy;
    float2 out=float2(-along.y,along.x)*(site%2==0 ? -1. : 1.);
    float travel=1.-exp(-age*(grain ? 5.8 : 2.95));
    float reach=(.043+.044*strength+.029*burst)*(.45+.8*v.x)*travel;
    // Neighbouring motes lift in small groups, breaking the outline
    // of the sheet before the fine fraction has time to disperse.
    float3 jet=random3(float2(site*12+mote/4,plume.axis.z+73.));
    reach*=.68+.68*jet.x;
    float across=(site<2 ? .064 : .055)+.032*(r.z-.5)+reach;
    float aft=(site<2 ? .052 : -.059)+.095*(r.x-.5)+.060*(jet.y-.5)-reach*(.56+.87*(v.y-.5));
    // Small curling motions decelerate as the plume spreads.
    float curl=6.28*(w.x+.65*u);
    aft+=.012*travel*sin(curl);
    across+=.008*travel*cos(curl);
    float2 xz=plume.origin.xy+size*(along*aft+out*across);
    float rise=(1.-exp(-age*(grain ? 11. : 4.8)))*(1.-u*u);
    float lift=(.016+.033*strength+.020*burst)*(.31+.96*v.z)*rise;
    float3 p=float3(xz.x,plume.floor[site]+size*(.002+lift*(grain ? .66 : 1.)),xz.y);
    float4 clip=submergedClip(p,f);
    float radius=grain ? .00072+.0011*w.z : (.012+.017*w.z)*(.85+1.09*travel+.46*u);
    float2 uv=float2(corner&1,corner>>1)*2.-1.;
    clip.xy+=uv*size*radius/(f.upTan.w*float2(f.rightAspect.w,1.));
    float fade=smoothstep(0.,grain ? .05 : .16,age)*(1.-smoothstep(.21,1.,u));
    float alpha=grain ? 1.12*sqrt(strength) : .564*strength/(1.+1.22*age);
    float3 color=grain ? mix(float3(.15,.105,.068),float3(1.,.89,.66),w.x)
                       : float3(.803,.643,.439)*(.89+.23*w.x);
    float3 surface=p+radius*size*(uv.x*f.rightAspect.xyz+uv.y*f.upTan.xyz);
    float2 drift=along*(-.032*travel)+out*(.054*travel);
    float3 pattern=grain ? float3(-1.) : float3((surface.xz-drift)*10.,2.+lift*5.+u*.36);
    float3 sun=shadowPosition(surface,f);
    sun.xy=sun.xy*float2(.5,-.5)+.5;
    return {clip,uv,sun,surface,half4(half3(color),half(saturate(alpha*fade))),pattern};
}
fragment half4 siltFragment(SiltVertex v [[stage_in]],depth2d<float> shadow [[texture(0)]],depth2d<float> wideSun [[texture(28)]],
                            constant AquaFrame& f [[buffer(1)]],constant AquaSwimmerShadow *swimmers [[buffer(2)]],
                            texture3d<half> field [[texture(20)]],texture2d<half> film [[texture(21)]]){
    half edge=half(saturate(1.-dot(v.uv,v.uv)));
    // Sample the same tileable volume as the morning clouds, in moving
    // water coordinates. This avoids hashing a noise field per fragment.
    if(v.pattern.z>=0.){
        half2 swirl=field.sample(volumeSampler,v.pattern).rg;
        edge*=clamp(1.02h+dot(swirl-.5h,half2(1.4h,1.85h)),.35h,1.58h);
    }
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float amount=1.-shadow.sample_compare(s,v.sun.xy,v.sun.z-.00022);
    float2 edgeUV=abs(v.sun.xy*2.-1.);
    float blend=sunBlend(max(edgeUV.x,edgeUV.y));
    if(blend>0.)amount=mix(amount,streetShade(v.world,f,wideSun,0.),blend);
    swimmerLighting(v.world,f,swimmers,film,false,amount);
    half3 c=v.color.rgb*mix(half3(1.),half3(.68h,.74h,.81h),half(amount));
    return half4(c,saturate(v.color.a*edge*edge));
}
