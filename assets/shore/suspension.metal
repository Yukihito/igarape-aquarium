// Shared with D3D12. Integrate only suspended sediment over the existing
// clear-water image. The visible grains and eddies keep their own depth test.
#ifdef __METAL_VERSION__
#define MUD_DATA , constant AquaSiltCloud& mud, constant float4 *mudShape
#define MUD_LIGHT , constant AquaSwimmerShadow *swimmers, texture2d<half> membraneMap, depth2d<float> shadow, texture3d<half> cloudField STREET_SUN
#else
#define MUD_DATA
#define MUD_LIGHT
#endif

// Four simultaneous midpoint samples. Reject each swimmer's entire trail
// against the finite segment, including the depth of the foreground animal.
float4 siltAlong(float3 start,float3 step MUD_DATA){
    float3 last=start+step*3.;
    float3 lo=min(start,last),hi=max(start,last);
    float4 density=float4(0.,0.,0.,0.);
    for(uint group=0;group<AquaSwimWakes;group++){
        float4 a=mud.lower[group],b=mud.upper[group];
        if(a.w==b.w || any(hi<a.xyz) || any(lo>b.xyz))continue;
#ifndef __METAL_VERSION__
        [loop]
#endif
        for(uint i=uint(a.w);i<uint(b.w);i++){
            float4 center=mud.centers[i];
            float3 k=mudShape[i].xyz;
            float3 d=start-center.xyz;
            // Squared ellipsoidal distance is quadratic along the ray.
            float3 ds=step*k;
            float4 t=float4(0.,1.,2.,3.);
            float4 r2=dot(d,d*k)+t*(2.*dot(d,ds)+t*dot(step,ds));
            density+=center.w*exp2(-1.42*max(r2,0.));
        }
    }
    return min(density,2.);
}

float3 suspendedLight(float3 clearWater,float2 surface,float3 view,float3 normal,float depth,
                      AQUA_FRAME f MUD_DATA MUD_LIGHT){
    if(mud.upper[AquaSwimWakes-1].w==0.)return clearWater;
    float3 dir=refract(view,normal,.75);
    float ds=.25*depth/max(.25,-dir.y);
    float3 step=dir*ds;
    float3 start=float3(surface.x,0.,surface.y)+.5*step;
#ifdef __METAL_VERSION__
    float4 density=siltAlong(start,step,mud,mudShape);
#else
    float4 density=siltAlong(start,step);
#endif
    if(all(density<.0001))return clearWater;

    float3 sunlight=refract(-normalize(f.light.xyz),float3(0,1,0),.75);
    float mu=dot(-dir,sunlight);
    const float g=.26;
    float phase=(1.-g*g)*pow(1.+g*g-2.*g*mu,-1.5);
    const float3 extinction=float3(1.49,1.04,.86);
    // The banks are thin. Evaluate light and turbulent detail once, at
    // the density-weighted depth. Extinction still spans all four slices.
    float total=dot(density,float4(1.,1.,1.,1.));
    float offset=dot(density,float4(0.,1.,2.,3.))/total;
    float3 p=start+offset*step;
    float3 uv=p*8.+float3(0.,-.18*f.eyeTime.w,0.);
    float3 q=shadowPosition(p,f);
#ifdef __METAL_VERSION__
    constexpr sampler test(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float lit=shadow.sample_compare(test,q.xy*float2(.5,-.5)+.5,q.z-.00022);
    float2 swirl=float2(cloudField.sample(volumeSampler,uv,level(0)).rg);
#else
    float lit=shadow.SampleCmpLevelZero(pcf,q.xy*float2(.5,-.5)+.5,q.z-.00022);
    float2 swirl=cloudField.SampleLevel(volumeSampler,uv,0).rg;
#endif
    float blend=sunBlend(max(abs(q.x),abs(q.y)));
    float shadeAmount=1.-lit;
    if(blend>0.)shadeAmount=mix(shadeAmount,streetShade(p,f,wideSun,0.),blend);
#ifdef __METAL_VERSION__
    swimmerLighting(p,f,swimmers,membraneMap,false,shadeAmount);
#else
    swimmerLighting(p,f,membraneMap,false,shadeAmount);
#endif
    float3 direct=(1.-shadeAmount)*phase*float3(.98,.94,.84)*exp(-extinction*(p.y/sunlight.y));
    float3 light=float3(.88,.72,.48)*(.42+direct);
    float3 path=exp(-extinction*((offset+.5)*ds));
    light=mix(float3(.49,.625,.65),light,path);
    float dust=total*clamp(.1+dot(swirl,float2(.8,1.)),.5,1.6);
    return mix(clearWater,light,1.-exp(-6.5*dust*ds));
}
#undef MUD_LIGHT
#undef MUD_DATA
