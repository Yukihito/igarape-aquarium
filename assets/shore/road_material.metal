// Only the road material is time independent at a fixed viewpoint.
// The animated shadow, focused light, water and lens still run every frame.
float3 roadMaterial(Surface v,float3 n,float3 view,float3 light,float pixel,
                    texture2d<float> cracks,
                    texture2d<float> asphalt,texture2d<float> asphaltDetail,
                    texture2d<float> silt,texture2d<float> siltDetail,
                    texture2d<float> humus,texture2d<float> soilDetail,texture2d_array<half> micro){
    float3 p=v.world;
    // Worn differs from inset by at most .0165 m. Beyond that, a
    // 12 mm drop completely replaces the asphalt. Skip its fractured
    // paint, grain and highlights only for whole groups, so neighbouring
    // pixels still agree on derivatives at the transition.
    if(simd_all(v.uv.x>.017 && v.uv.y>.012 && p.x<3.48))
        return fracture(p,n,light,v.uv,v.local.y,asphalt,silt,siltDetail);
    Grain road=groundGrain(p.xz/.49,roadMean,asphalt,asphaltDetail);
    // Keep the binder, fine aggregate and paint in the same coordinate frame.
    float2 coord=p.xz/.193;
    float2 dx=dfdx(coord),dy=dfdy(coord);
    float fine=1.-smoothstep(.0012,.0045,pixel);
    if(micro.get_width()>1 && fine>0.){
        float4 chip=float4(micro.sample(microSampler,coord,0,gradient2d(dx,dy)));
        float resolve=fine*smoothstep(.11,.75,road.color.a);
        road.detail.rg+=.62*(.5-chip.rg)*resolve;
        road.detail.a*=1.-.49*chip.b*resolve;
        road.color.a=saturate(road.color.a+.29*(chip.a-.5)*resolve);
    }
    float3 c=pavement(p,v.local.x,n,view,light,pixel,road,v.uv.x,v.local.z,cracks)*v.tint;
    float fill=v.local.y;
    if(v.uv.x>-.075 || fill>0.){
        float worn=v.uv.x+.022*(road.color.a-.5)+.011*(noise(p.xz*101.)-.5);
        float edge=1.-smoothstep(0.,.057,abs(worn+.014));
        c*=1.-.19*edge*(1.-fill);
        float broken=smoothstep(.002,.012,v.uv.y+.38*min(0.,worn));
        // Opaque silt in the slip gives way to thin streaks over the
        // paint and road grain on the outside of the washout.
        float flecks=.56*(road.color.a-.5)+.37*(noise(p.xz*26.)-.5);
        float deposit=saturate(fill*(.64+flecks));
        float sand=max(deposit,smoothstep(-.072,.035,worn)*fill);
        float3 base=fracture(p,n,light,v.uv,fill,asphalt,silt,siltDetail);
        c=mix(c,base,max(broken,sand));
    }
    // Run the same soil over the road edge, with fingers of dark,
    // wet silt between the stones. The two meshes share the seam UV.
    if(p.x>3.48 && abs(p.z+5.5)<2.36){
        float2 st=float2(p.x-4.4+.45*p.y,p.z);
        float fingers=.38*fbm(p.xz*4.)+.14*(noise(p.xz*38.)-.5);
        float reach=1.-smoothstep(1.53,2.33,abs(p.z+5.5)+.19*(noise(p.xz*5.)-.5));
        float edge=smoothstep(-.24,.02,st.x+reach*(.16+fingers));
        c=mix(c,forestFloor(p,n,light,st,0.,humus,soilDetail),edge*reach);
    }
    return c;
}

fragment float4 bakeRoad(Surface v [[stage_in]],uint face [[primitive_id]],constant AquaFrame& f [[buffer(1)]],
                         texture2d<float> cracks [[texture(24)]],
                         texture2d<float> asphalt [[texture(8)]],texture2d<float> asphaltDetail [[texture(9)]],
                         texture2d<float> silt [[texture(10)]],texture2d<float> siltDetail [[texture(11)]],
                         texture2d<float> humus [[texture(12)]],texture2d<float> soilDetail [[texture(13)]],
                         texture2d_array<half> micro [[texture(27)]]){
    float3 view=normalize(f.eyeTime.xyz-v.world);
    float pixel=max(.00006,length(fwidth(v.world.xz))*.64);
    return float4(roadMaterial(v,normalize(v.normal),view,f.light.xyz,pixel,cracks,
                               asphalt,asphaltDetail,silt,siltDetail,humus,soilDetail,micro),float(face&2047u));
}
