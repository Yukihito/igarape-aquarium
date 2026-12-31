// One fixed patch per animal. The relief is independent of the camera,
// so it can be reused across frames even as the refracted image moves.
struct PrintVertex {
    float4 clip [[position]];
    float2 claw;
    float load;
};
constant float printScale=2000.; // two texels per mm
float2 printCentre(uint i){
    return (float2(i%AquaTrackColumns,i/AquaTrackColumns)+.5)*float(AquaTrackTile);
}
vertex PrintVertex printVertex(uint vid [[vertex_id]],uint id [[instance_id]],
                               device const AquaImprint *marks [[buffer(0)]],
                               constant float& now [[buffer(1)]]){
    AquaImprint m=marks[id];
    float2 u=float2(vid&1u,vid>>1u)*2.-1.;
    float2 axis=m.cut.xy;
    // Older cuts slump at the edges as they fill. Leave a gutter
    // even on a turn near the boundary of a crawler's patch.
    float age=saturate((now-m.site.w)/float(AquaTrackSeconds));
    float2 extent=float2(m.cut.z,.49+.23*m.cut.z)*(1.+float2(.08,.34)*age);
    if(any(abs(m.site.xy)*printScale>float(AquaTrackTile)*.5-10.))
        return {float4(-2.,-2.,0.,1.),float2(0.),0.};
    float2 local=1.95*u*extent;
    float2 offset=axis*local.x+float2(-axis.y,axis.x)*local.y;
    float2 pos=printCentre(uint(m.site.z))+m.site.xy*printScale+2.*offset;
    float2 size=float2(AquaTrackColumns,AquaCrawlers/AquaTrackColumns)*float(AquaTrackTile);
    float2 clip=pos/size*float2(2.,-2.)+float2(-1.,1.);
    float load=m.cut.w*(1.-smoothstep(.12,1.,age));
    return {float4(clip,0.,1.),1.95*u,load};
}
fragment half printRelief(PrintVertex v [[stage_in]]){
    // The three tiny claws merge into one tapered hollow in wet silt.
    // Leave a low crescent of displaced sediment at the end of the push.
    float2 p=v.claw;
    p.y*=1.-.22*p.x;
    float r=dot(p,p);
    float pit=exp(-2.15*r);
    float rim=exp(-4.6*(r-1.05)*(r-1.05))*(.095+.15*saturate(p.x));
    return half((rim-pit)*v.load);
}

float3 trackedSand(float3 c,Surface v,float pixel,float3 light,
                   constant float4 *patches,texture2d<half> tracks){
    if(v.uv.x<.055 || pixel>.00175)return c;
    constexpr sampler tap(coord::pixel,filter::linear,address::clamp_to_edge);
    for(uint i=0;i<AquaCrawlers;i++){
        float2 d=(v.world.xz-patches[i].xy)*printScale;
        if(any(abs(d)>float(AquaTrackTile)*.5-2.))continue;
        float2 q=printCentre(i)+d;
        float h=tracks.sample(tap,q).x;
        float2 dx=float2(.85,0.);
        float2 slope=float2(tracks.sample(tap,q+dx).x-tracks.sample(tap,q-dx).x,
                            tracks.sample(tap,q+dx.yx).x-tracks.sample(tap,q-dx.yx).x);
        if(h==0. && all(slope==0.))continue;
        float strength=1.-smoothstep(.00045,.00175,pixel);
        float roughness=.69+.59*noise(v.world.xz*1270.);
        // The base already includes grain detail, even in the road cache.
        // Relight only the change in slope, with a little occlusion in the pit.
        float3 n=normalize(v.normal);
        float3 cut=normalize(n-float3(slope.x,0.,slope.y)*(.74*roughness));
        float resolved=sandLight(cut,light)/sandLight(n,light)-1.+.078*clamp(h,-1.,0.);
        // Keep the track legible when opposite slopes merge into one pixel.
        float distant=dot(-slope,light.xz)*.62+min(h,0.)*.43+max(h,0.)*.28;
        float blend=smoothstep(.00029,.00071,pixel);
        c*=1.+strength*mix(resolved,clamp(distant,-.62,.44)*roughness,blend);
    }
    return c;
}
