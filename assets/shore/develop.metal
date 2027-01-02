// Gather after water, shafts and glare, before grain. Paired samples keep
// contrast centred on thin wires, with no temporal jitter while walking.
fragment float4 develop(Screen in [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                        texture2d<half> image [[texture(0)]]){
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    uint2 pixel=uint2(in.clip.xy);
    half4 center=image.read(pixel);
    float radius=abs(float(center.a));
    if(radius<.25)return finishFrame(float3(center.rgb),pixel,f);
    // Group the lobes of a soft, symmetric aperture in bilinear pairs.
    // At full radius the four offsets cover every pixel from -3 to +3.
    float2 step=radius/float2(image.get_width(),image.get_height());
    const float offset[]={-.62,-.18,.18,.62};
    const half lobe[]={.43h,1.h,1.h,.43h};
    // Only the far side has a narrow core and a broader skirt. Fade
    // both in together as the signed blur grows from one to three pixels.
    float diffusion=smoothstep(1.,3.,float(center.a));
    half3 sum=0.h;
    half weight=0.h;
    for(int y=0;y<4;y++){
        for(int x=0;x<4;x++){
            float2 d=float2(offset[x],offset[y]);
            // Leave the inner four taps in place. The other twelve
            // reach further without changing the depth acceptance cone.
            float extent=length(d);
            float spread=extent>.5?diffusion:0.;
            d*=1.+.21*spread;
            half4 tap=image.sample(s,in.uv+step*d,level(0.));
            // A sharp foreground object must not paint its colour into
            // the sky behind it. A soft near edge can pick up background.
            float reach=center.a<0.h?1.:smoothstep(-.25,.55,abs(float(tap.a))-radius*extent);
            half w=half(reach)*lobe[x]*lobe[y];
            // Let bright highlights contribute more to the skirt.
            // Normalize all three channels with the same scalar weight.
            half light=dot(tap.rgb,half3(.22h,.70h,.08h));
            w*=1.h+half(spread)*(.22h+.39h*smoothstep(.55h,1.h,light));
            sum+=w*tap.rgb;
            weight+=w;
        }
    }
    // Retain the centre at isolated depth discontinuities.
    float3 c=mix(float3(center.rgb),float3(sum/max(weight,.001h)),
                 smoothstep(.25,1.,radius)*smoothstep(.001,1.,float(weight)));
    // The core retains the existing focus drift and MSAA. No edge boost.
    c=mix(c,float3(center.rgb),.26*diffusion);
    return finishFrame(c,pixel,f);
}
