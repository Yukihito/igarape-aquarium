// Same sun shear as shadowPosition, relative to the swimmer, in model metres.
// Leave room for the pitched fan and the filter on both sides of each tile.
constant float filmExtent=.76;
float2 filmUV(float3 d,constant AquaFrame& f){
    return .5+(d.xz-d.y*f.light.xz/f.light.y)/filmExtent;
}
struct MembraneVertex {
    float4 clip [[position]];
    float span,incidence,height;
};
vertex MembraneVertex membraneVertex(uint id [[vertex_id]],device const AquaVertex* mesh [[buffer(0)]],
                       constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]]){
    AquaVertex a=mesh[id];
    if(!freeBlade(a.material))return {float4(0,0,-1,1),0.,0.,0.};
    Surface v=deform(a,poses,f);
    float4 center=poses[uint(a.animal)].center;
    float3 d=(v.world-center.xyz)/center.w;
    float2 uv=filmUV(d,f);
    uv.x=(uv.x+a.animal)/float(AquaSwimWakes);
    return {float4(uv*float2(2.,-2.)+float2(-1.,1.),0.,1.),
            v.uv.y,dot(normalize(v.normal),f.light.xyz),d.y};
}
fragment half2 membraneDepth(MembraneVertex v [[stage_in]]){
    // Green-channel extinction of transmittedLight. Store the weighted
    // mean height as a moment to reject receivers above the membrane.
    float tau=.29*lobePath(v.span,v.incidence);
    return half2(tau,tau*v.height);
}

float filmTransmission(float2 uv,float height,uint tile,texture2d<half> film){
    uv.x=(uv.x+float(tile))/float(AquaSwimWakes);
    constexpr sampler tap(coord::normalized,filter::linear);
    // Broaden the footprint as the animal leaves the bottom.
    float spread=clamp(.00078-.005*height,.00078,.0018)/filmExtent;
    float2 step=spread*float2(1./float(AquaSwimWakes),1.);
    float2 sum=float2(film.sample(tap,uv+step,level(0)).rg+film.sample(tap,uv-step,level(0)).rg
                    +film.sample(tap,uv+float2(step.x,-step.y),level(0)).rg
                    +film.sample(tap,uv+float2(-step.x,step.y),level(0)).rg);
    float gap=sum.y/max(.0001,sum.x)-height;
    return exp2(-.25*sum.x*smoothstep(0.,.004,gap));
}

// Soft occlusion of ambient light, directly below the animal even when
// its cast shadow is displaced towards the far wall of the hollow.
float bellyContact(float3 p,constant AquaSwimmerShadow& body){
    float nearest=1.;
    float4 foot=body.belly[0];
    for(int j=1;j<AquaBellyStations;j++){
        float4 a=body.belly[j-1],b=body.belly[j];
        float2 axis=b.xz-a.xz;
        float t=saturate(dot(p.xz-a.xz,axis)/max(1.e-7,dot(axis,axis)));
        float4 q=mix(a,b,t);
        float2 offset=p.xz-q.xz;
        float r2=dot(offset,offset);
        if(r2<nearest){ nearest=r2; foot=q; }
    }
    float gap=max(0.,foot.y-p.y);
    float width=1.48*foot.w+.48*gap;
    float fade=1.-smoothstep(.06,.11,gap/body.center.w);
    return .44*fade*exp2(-nearest/(width*width)-1.85*gap/foot.w);
}
float swimmerLighting(float3 p,constant AquaFrame& f,constant AquaSwimmerShadow *swimmers,
                       texture2d<half> film,bool bed,thread float& shadow){
    // There is one swimmer per hollow. Their sub-metre light maps
    // are disjoint, so only the nearest can affect this receiver.
    uint tile=0;
    float nearest=1.;
    for(uint i=0;i<AquaSwimWakes;i++){
        float2 offset=p.xz-swimmers[i].center.xz;
        float r2=dot(offset,offset);
        if(r2<nearest){ nearest=r2; tile=i; }
    }
    if(nearest>=1.)return 1.;
    constant AquaSwimmerShadow& body=swimmers[tile];
    float3 d=(p-body.center.xyz)/body.center.w;
    float2 uv=filmUV(d,f);
    if(all(abs(uv-.5)<.49) && shadow<1.){
        // Match the falloff at the edge of the main sun map.
        float2 q=abs(shadowPosition(p,f).xy);
        float edge=smoothstep(.90,.996,max(q.x,q.y));
        float pass=filmTransmission(uv,d.y,tile,film);
        shadow+=(1.-shadow)*(1.-pass)*(1.-edge);
    }
    if(bed && abs(d.y)<.20 && dot(d.xz,d.xz)<.09)
        return 1.-bellyContact(p,body);
    return 1.;
}
