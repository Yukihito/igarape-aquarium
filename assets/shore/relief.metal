// Feather the outer 6% into the opposite border before differentiating.
// The generated image is diffuse colour, not a measured displacement scan.
float3 reliefTile(texture2d<float> src,float2 uv,float lod){
    constexpr sampler tap(address::clamp_to_edge,filter::linear,mip_filter::linear);
    float2 q=fract(uv)*.94;
    float2 w=1.-smoothstep(0.,.06,q);
    float3 a=src.sample(tap,q,level(lod)).rgb;
    if(w.x>0.)a=mix(a,src.sample(tap,q+float2(.94,0),level(lod)).rgb,w.x);
    if(w.y>0.){
        float3 b=src.sample(tap,q+float2(0,.94),level(lod)).rgb;
        if(w.x>0.)b=mix(b,src.sample(tap,q+.94,level(lod)).rgb,w.x);
        a=mix(a,b,w.y);
    }
    return a;
}
float surfaceLuma(float3 c){ return dot(c,float3(.23,.68,.09)); }

kernel void bakeRelief(texture2d<float> src [[texture(0)]],
                         constant uint& bark [[buffer(0)]],
                         texture2d<float,access::write> color [[texture(1)]],
                         texture2d<float,access::write> detail [[texture(2)]],
                         uint2 id [[thread_position_in_grid]]){
    uint2 size=uint2(color.get_width(),color.get_height());
    if(any(id>=size))return;
    float2 texel=1./float2(size), uv=(float2(id)+.5)*texel;
    float3 base=reliefTile(src,uv,0.);
    float l=surfaceLuma(base), local=surfaceLuma(reliefTile(src,uv,3.));
    float relief=l-local;
    float pore=smoothstep(.035,.22,-relief);
    float2 slope;
    for(int i=0;i<2;i++){
        float2 d=i==0?float2(texel.x,0):float2(0,texel.y);
        float fine=surfaceLuma(reliefTile(src,uv+d,0.)-reliefTile(src,uv-d,0.));
        float broad=surfaceLuma(reliefTile(src,uv+d*3.,1.5)-reliefTile(src,uv-d*3.,1.5));
        slope[i]=fine*1.35+broad*1.7;
        if(bark){
            // Flaky edges and the wider shoulders of the furrows. Keep
            // the broad slope in the map as the fine detail mips out.
            float ridge=surfaceLuma(reliefTile(src,uv+d*9.,2.8)-reliefTile(src,uv-d*9.,2.8));
            slope[i]=fine*.72+broad*1.38+ridge*1.58;
        }
    }
    float rough=clamp(.77-.86*relief+.14*pore,.48,.99);
    color.write(float4(base,.5+relief*2.),id);
    detail.write(float4(.5+slope*.5,rough,1.-.48*pore),id);
}
