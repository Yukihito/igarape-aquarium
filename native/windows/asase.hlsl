// Only the colour pass needs this mask. Shadows, reflections, and the
// acceleration structure continue to use the actual swaying mesh.
Surface streetView(AquaVertex a) {
    Surface v = street(a);
    if (detailMask & 8u) v.clip = bankClip(v.world,a);
    // Never compress the dry half of a kerb to simulate underwater depth.
    else if ((detailMask & 16u) && physicalWithoutDXR(v.kind)) v.clip = project(v.world,f);
    return v;
}

float4 streetSurface(Surface v) : SV_Target {
    float4 c = streetColor(v,false);
    if ((detailMask & 16u) && v.kind == ShoreCurb) {
        float rise = 0.;
        // Keep the mesh, concrete texture and damp stain fixed. Only the
        // signed depth at the wet/dry boundary follows the passing crest.
        [branch] if ((detailMask & 32u) && abs(v.world.y) < .018) {
            float3 view = normalize(v.world-f.eyeTime.xyz);
            if (view.y < -.04) {
                float2 p = f.eyeTime.xz - view.xz*(f.eyeTime.y/view.y);
                rise = bankElevation(p,view,contactSurface(p,f,shoreMap),
                                     windSample(p,f,slopes,shoreMap,waveTable,false));
                rise += curbMeniscus(p,view,rise).z;
                rise *= 1.-smoothstep(.009,.018,abs(v.world.y));
            }
        }
        c.a -= rise;
        c.rgb = dampCurb(c.rgb,v,rise);
    }
    return c;
}

[numthreads(8,8,1)]
void resolveStreet(uint3 at:SV_DispatchThreadID){
    uint w,h;
    sceneOut.GetDimensions(w,h);
    if(at.x>=w || at.y>=h) return;
    uint2 p=at.xy;
    float4 sum=colorSamples.Load(p,0);
    float nearest=zSamples.Load(p,0);
    // Average signed waterline height with colour. Reverse Z keeps the closest surface.
    [unroll] for(uint i=1;i<SCENE_SAMPLES;i++){
        sum+=colorSamples.Load(p,i);
        nearest=max(nearest,zSamples.Load(p,i));
    }
    nearestOut[p]=nearest;
    sceneOut[p]=sum/SCENE_SAMPLES;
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
