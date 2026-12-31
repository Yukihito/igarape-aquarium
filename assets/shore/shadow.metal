float shade(float3 p,float3 n,bool rounded,depth2d<float> map,constant AquaFrame& f){
    float3 q=shadowPosition(p,f);
    float2 uv=q.xy*float2(.5,-.5)+.5;
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float texel=1./float(map.get_width());
    float bias=.00022;
    float incidence=dot(n,f.light.xyz);
    // The fade at the edge of the map is complete here. The local
    // self-shading of a rounded post still applies outside the map.
    if(max(abs(q.x),abs(q.y))>=.996)
        return rounded ? mix(.86,0.,smoothstep(-.04,.41,incidence)) : 0.;
    if(rounded){
        // In this sheared projection depth is height. Allow for the height
        // change across the filter on the sunlit side of a curved tube.
        float pitch=2.*f.lightRight.w*texel;
        float slope=length(n.xz)*f.light.y/max(.15,incidence);
        bias+=.091*min(.024,1.85*pitch*slope);
    }
    float receiver=q.z-bias;
    float sum=0.;
    for(int j=-1;j<=1;++j){
        for(int i=-1;i<=1;++i){
            float weight=float((2-abs(i))*(2-abs(j)));
            sum+=weight*map.sample_compare(s,uv+float2(i,j)*texel,receiver);
        }
    }
    float shadow=1.-sum/16.;
    // Filter coverage at two heights, rather than letting a single nearest
    // cable texel switch the entire filter from contact to distant shadow.
    float high=1.-.5*(map.sample_compare(s,uv,q.z-.091*2.5)
                     +map.sample_compare(s,uv,q.z-.091*4.5));
    if(shadow>0. && high>0.){
        float spread=.0035*6./f.lightRight.w;
        float penumbra=0.;
        for(int i=-3;i<=3;i++){
            float2 offset=float2(float(i)*.35,sin(2.4*float(i))*.52);
            penumbra+=map.sample_compare(s,uv+spread*offset,receiver);
        }
        shadow=mix(shadow,.74*(1.-penumbra/7.),high);
    }
    shadow*=1.-smoothstep(mix(.90,.58,high),.996,max(abs(q.x),abs(q.y)));
    // On the unlit side the pipe itself already blocks the sun. Use its
    // interpolated normal, even where the pipe is outside the sun map.
    return rounded ? mix(.86,shadow,smoothstep(-.04,.41,incidence)) : shadow;
}
