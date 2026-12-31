#ifdef PROBE_LIGHT
// Six directional irradiances per point. Never interpolate across the
// boundary between signed directions in the packed 3D texture.
float3 incidentCube(texture3d<half> probes,float3 at,float face){
    constexpr sampler linearCube(filter::linear,address::clamp_to_edge);
    float3 coord=float3(at.xy,(face*4.+at.z+.5)/24.);
    float3 rgb=float3(probes.sample(linearCube,coord,level(0.)).rgb);
    return rgb*rgb;
}
float3 swimmerFill(texture3d<half> probes,float3 p,float3 n,float3 base,float tissue){
    float3 at=float3((p.xz*8.+float2(35.5,56.5))/float2(71.,105.),clamp(-10.*p.y,0.,3.));
    float3 weight=n*n;
    float3 x=incidentCube(probes,at,n.x<0.?1.:0.);
    float3 y=incidentCube(probes,at,n.y<0.?3.:2.);
    float3 z=incidentCube(probes,at,n.z<0.?5.:4.);
    float3 floorLight=n.y<0.?y:incidentCube(probes,at,3.);
    // Warm reflected light also travels through the thin flaps. Replace
    // part of the old neutral fill, preserving pigment and the direct sun.
    float3 e=weight.x*x+weight.y*y+weight.z*z;
    e=mix(e,floorLight,tissue);
    float neutral=mix(.048,mix(.004,.096,step(n.y,0.)),weight.y);
    neutral=mix(neutral,.091,tissue);
    return base*.42*(e-neutral)/(.089+e);
}
#endif
