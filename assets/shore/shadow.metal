// Metal passes the fixed view explicitly. D3D12 declares it in the
// shared street descriptor table, including reflection and refraction.
#ifdef __METAL_VERSION__
#define STREET_SUN , depth2d<float> wideSun
#define SUN_ARG , wideSun
#else
#define STREET_SUN
#define SUN_ARG
#endif

float sunBlend(float edge){
    return smoothstep(.66,.975,edge);
}

float streetFade(float edge){
    return smoothstep(.76,.997,edge);
}

// The fixed sun map already contains the poles. Supply only the missing
// weight on the dry road, in the same light coordinates even on the hill.
float distantPower(float3 p,constant AquaFrame& f,float pixel,texture2d<float> coverage){
    float2 q=widePosition(p,f).xy;
    float fade=streetFade(max(abs(q.x),abs(q.y)));
    if(fade==0.)return 0.;
    float2 local=abs(shadowPosition(p,f).xy);
    float2 uv=(q*float2(8.,20.)+float2(8.,48.))/float2(56.,112.);
    // Grazing views span many texels along a wire but few across it.
    float lod=clamp(log2(pixel*8.),.38,2.6);
    constexpr sampler tap(filter::linear,mip_filter::linear,address::clamp_to_edge);
    return fade*sunBlend(max(local.x,local.y))*coverage.sample(tap,uv,level(lod)).r;
}

// Compare before filtering. The footprint is measured in metres, not
// camera pixels, so the wire coverage stays put when the walker moves.
float streetShade(float3 p,constant AquaFrame& f,depth2d<float> map,float bias){
    float3 q=widePosition(p,f);
    float edge=max(abs(q.x),abs(q.y));
    if(edge>=.997)return 0.;
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float2 uv=q.xy*float2(.5,-.5)+.5;
    float receiver=q.z-max(.00065,bias);
    // Four rotated bilinear footprints cover a 3 cm penumbra. Spreading
    // along both axes avoids rows of identical tests across a thin wire.
    float2 a=float2(.015/16.,.005/40.);
    float2 b=float2(-.006/16.,.012/40.);
    float lit=map.sample_compare(s,uv+a,receiver)+map.sample_compare(s,uv-a,receiver)
             +map.sample_compare(s,uv+b,receiver)+map.sample_compare(s,uv-b,receiver);
    return (1.-lit*.25)*(1.-streetFade(edge));
}

float shade(float3 p,float3 n,bool rounded,depth2d<float> map,constant AquaFrame& f STREET_SUN){
    float3 q=shadowPosition(p,f);
    float2 uv=q.xy*float2(.5,-.5)+.5;
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float texel=1./float(map.get_width());
    float bias=.00022;
    float incidence=dot(n,f.light.xyz);
    float blend=sunBlend(max(abs(q.x),abs(q.y)));
    float broad=0.;
    if(blend>0.){
        float slope=rounded ? length(n.xz)*f.light.y/max(.15,incidence) : 0.;
        broad=streetShade(p,f,wideSun,.091*min(.048,.032*slope));
        if(blend>=1.)return rounded ? mix(.86,broad,smoothstep(-.04,.41,incidence)) : broad;
    }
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
    shadow=mix(shadow,broad,blend);
    // On the unlit side the pipe itself already blocks the sun. Use its
    // interpolated normal, even where the pipe is outside the sun map.
    return rounded ? mix(.86,shadow,smoothstep(-.04,.41,incidence)) : shadow;
}
