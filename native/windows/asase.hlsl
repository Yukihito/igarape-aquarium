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
    c+=focusedLight(v.world,max(.00006,length(fwidth(v.world.xz))*.64));
    c*=lerp(float3(1.,1.,1.),float3(.51,.575,.665),shadeAmount*.65);
    return float4(c,alpha);
}

Texture2DMS<float4,2> colorSamples : register(t35);
Texture2DMS<float,2> zSamples : register(t36);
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

float4 water(Screen s):SV_Target {
    float4 scene=sceneColor.Load(int3(s.clip.xy,0));
    float3 dir=ray(s.uv,f);
    return composeWater(scene,dir,s,sceneColor);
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
