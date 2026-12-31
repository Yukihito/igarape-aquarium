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
