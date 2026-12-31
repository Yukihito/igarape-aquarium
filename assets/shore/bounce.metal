#ifdef BANK_LIGHT
// One texture binding for the bank study or the three stacked regions.
// Sample in world/rest space so camera motion, refraction and wind do not
// change the lighting coordinates. Alpha zero means no correction.
float3 bounceGain(texture2d<half> bank,float2 xy,float neutral,float knee) {
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    half4 value=bank.sample(s,xy/float2(bank.get_width(),bank.get_height()),level(0.));
    float3 energy=float3(value.rgb*value.rgb);
    return float(value.a)*(energy-neutral)/(energy+knee);
}
float bankWeight(float2 q){
    float2 edge=float2(1.5,3.)-abs(q);
    return smoothstep(.08,.70,min(edge.x,edge.y));
}
// Keep the hot road shaders independent of mesh kinds and chart varyings.
// Only the narrow border of the 1 cm washout samples both ground maps.
float3 groundGain(float2 p,texture2d<half> bank){
    if(bank.get_width()==1)return 0.;
    float2 q=p-float2(4.5,-5.5);
    float fine=bankWeight(q);
    float3 gain=0.;
    if(fine>0.)gain=fine*bounceGain(bank,q*100.+float2(160,320),.008,.085);
    if(bank.get_width()==1024 && fine<1.){
        float outer=smoothstep(0.,3.,min(12.-abs(p.x),20.-abs(p.y)));
        if(outer>0.)gain+=(1.-fine)*outer*bounceGain(bank,p*24.+float2(304,1152),.008,.085);
    }
    return gain;
}
float3 chartGain(Surface v,texture2d<half> bank){
    bool kerb=v.kind==ShoreCurb;
    float2 uv=kerb?v.local.xy:float2(v.trunkAxis.xy);
    if(uv.x<=0. || bank.get_width()==1)return 0.;
    float2 q=v.world.xz-float2(4.5,-5.5);
    if(kerb && v.world.x>0. && abs(q.y)<2.)
        return bounceGain(bank,uv,.008,.085)*bankWeight(q);
    if(bank.get_width()!=1024)return 0.;
    return bounceGain(bank,uv+float2(0,640),.008,.085);
}
#define BANK_ARGUMENT texture2d<half> bank [[texture(25)]],
#define BANK_ROAD bank,
#else
#define BANK_ARGUMENT
#define BANK_ROAD
#endif
