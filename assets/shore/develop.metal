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
    half3 sum=0.h;
    half weight=0.h;
    for(int y=0;y<4;y++){
        for(int x=0;x<4;x++){
            float2 d=float2(offset[x],offset[y]);
            half4 tap=image.sample(s,in.uv+step*d,level(0.));
            // A sharp foreground object must not paint its colour into
            // the sky behind it. A soft near edge can pick up background.
            float reach=center.a<0.h?1.:smoothstep(-.25,.55,abs(float(tap.a))-radius*length(d));
            half w=half(reach)*lobe[x]*lobe[y];
            sum+=w*tap.rgb;
            weight+=w;
        }
    }
    // Retain the centre at isolated depth discontinuities.
    float3 c=mix(float3(center.rgb),float3(sum/max(weight,.001h)),
                 smoothstep(.25,1.,radius)*smoothstep(.001,1.,float(weight)));
    return finishFrame(c,pixel,f);
}
