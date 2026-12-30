// Keep the actual pose, including travel, bank and spine flex. Other
// animals are simulated by Rust but not drawn until their passes are ready.
Surface swimmer(AquaVertex a) {
    if (a.animal < 0. || a.animal >= AquaSwimWakes){
        Surface hidden=(Surface)0;
        hidden.clip=float4(0,0,-1,1);
        return hidden;
    }
    Surface v=deform(a);
    v.clip=submergedClip(v.world,f);
    return v;
}
float4 swimmerSun(AquaVertex a):SV_Position {
    if (a.animal < 0. || a.animal >= AquaSwimWakes) return float4(0,0,-1,1);
    return float4(shadowPosition(deform(a).world,f),1.);
}
float4 shell(Surface v):SV_Target {
    float3 viewDir=normalize(f.eyeTime.xyz-v.world), n=normalize(v.normal);
    if(dot(n,viewDir)<0.) n=-n;
    float shadeAmount=shade(v.world,n,false,shadow,f);
    if(v.kind==ShoreCuticle && hasMicro(micro)) n=skinRelief(v,n,micro);
    float alpha=v.world.y;
    float3 c=radiodontColor(v,n,viewDir,f.light.xyz,pigment,true,alpha,shadeAmount);
    c*=lerp(float3(1.,1.,1.),float3(.51,.575,.665),shadeAmount*.65);
    return float4(c,alpha);
}

Texture2DMS<float4,2> colorSamples : register(t25);
Texture2DMS<float,2> zSamples : register(t26);
RWTexture2D<float4> sceneOut : register(u0);
RWTexture2D<float> nearestOut : register(u1);

[numthreads(8,8,1)]
void resolveStreet(uint3 at:SV_DispatchThreadID){
    uint w,h;
    sceneOut.GetDimensions(w,h);
    if(at.x>=w || at.y>=h) return;
    uint2 p=at.xy;
    float4 a=colorSamples.Load(p,0), b=colorSamples.Load(p,1);
    // Reverse Z, including at a pebble or the edge of a kerb.
    nearestOut[p]=max(zSamples.Load(p,0),zSamples.Load(p,1));
    sceneOut[p]=.5*(a+b);
}

Texture2D<float4> sceneColor : register(t23);
Texture2D<float> sceneZ : register(t24);

// Apparent depth at the flat interface is already in submergedClip.
// Absorption, on the other hand, uses the true height below the surface.
float4 water(Screen s):SV_Target {
    float4 under=sceneColor.Load(int3(s.clip.xy,0));
    float3 dir=ray(s.uv,f);
    if(under.a>=0. || dir.y>=-.001) return float4(under.rgb,1.);
    float3 env=skyLight(dir*float3(1,-1,1),f,dawn,nextSky,false);
    float fresnel=pow(1.-saturate(-dir.y),4.);
    float coverage=smoothstep(0.,.0015,-under.a);
    float depth=max(0.,-under.a-.10);
    float3 attenuated=under.rgb*exp(-float3(1.42,.53,.30)*depth);
    float3 submerged=lerp(attenuated,float3(.49,.625,.65),saturate(-under.a*.88));
    float3 c=lerp(submerged,env,.086+.73*fresnel);
    c+=max(env-.94,0.)*(.105+.35*fresnel);
    return float4(lerp(under.rgb,c,coverage),1.);
}
float4 beforeWater(Screen s):SV_Target {
    return float4(sceneColor.Load(int3(s.clip.xy,0)).rgb,1.);
}
float4 columnView(Screen s):SV_Target {
    float d=saturate(-sceneColor.Load(int3(s.clip.xy,0)).a/.32);
    return float4(d,d,d,1.);
}
float4 distanceView(Screen s):SV_Target {
    float z=sceneZ.Load(int3(s.clip.xy,0));
    float metres=depthScale/((z+depthBias)*dot(ray(s.uv,f),f.forward.xyz));
    float d=1./(1.+metres);
    return float4(d,d,d,1.);
}
