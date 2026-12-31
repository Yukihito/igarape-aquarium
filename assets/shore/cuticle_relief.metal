// Linear data. Red and green hold the mean tangent normal, blue the
// horizon obstruction and alpha the displacement around the local mean.
constexpr sampler microSampler(address::repeat, filter::linear, mip_filter::linear, max_anisotropy(4));
float3 skinRelief(Surface v,float3 n,texture2d_array<half> micro){
    float u=v.uv.x;
    // Follow segment length and wrap around the undeformed trunk. The
    // seam stays on the underside, away from the dorsal muscle crowns.
    float2 st=float2(u*.337,atan2(v.local.z,v.local.y)*(.47746483));
    float2 dx=dfdx(st),dy=dfdy(st);
    float fade=(1.-smoothstep(.017,.055,max(length(dx),length(dy))))*smoothstep(-.25,.1,u);
    if(fade<=0.)return n;
    float2 slope=float2(micro.sample(microSampler,st,2,gradient2d(dx,dy)).rg)*2.-1.;
    float3 forward=float3(v.trunkAxis);
    float3 side=cross(forward,n);
    float3 along=cross(n,side);
    float crease=1.-smoothstep(.05,.32,abs(u-round(u)));
    float amount=.36+crease*(.32+.67*saturate(float(v.compression)));
    return normalize(n+amount*fade*(side*slope.y-along*slope.x));
}
