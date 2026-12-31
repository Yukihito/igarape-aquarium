// Small tangent plane centred on the sun. A fixed angular footprint keeps
// the bloom round even near a corner of a wide-angle view.
constant float sunWidth=.64;
float3x3 sunBasis(float3 sun) {
    float3 x=normalize(float3(-sun.z,0.,sun.x));
    return float3x3(x,cross(sun,x),sun);
}
kernel void extractSun(uint2 id [[thread_position_in_grid]],constant AquaFrame& f [[buffer(0)]],
                       texture2d<float> world [[texture(0)]],texture2d<half,access::write> out [[texture(1)]]) {
    constexpr sampler s(filter::linear,address::clamp_to_zero);
    float2 xy=((float2(id)+.5)/float(out.get_width())-.5)*sunWidth;
    float3 d=sunBasis(f.light.xyz)*float3(xy,1.);
    float z=dot(d,f.forward.xyz);
    float source=0.;
    if(z>0. && dot(xy,xy)<.15*.15){
        float2 uv=.5+float2(dot(d,f.rightAspect.xyz)/f.rightAspect.w,-dot(d,f.upTan.xyz))*(.5/(z*f.upTan.w));
        float2 texel=.55/float2(world.get_width(),world.get_height());
        // Threshold before filtering so a slit in the canopy can still shine.
        for(int i=0;i<4;i++){
            float2 offset=float2(i&1,i>>1)*2.-1.;
            float3 c=world.sample(s,uv+offset*texel,level(0)).rgb;
            source+=max(0.,dot(c,float3(.43,.49,.08))-.78);
        }
        source*=.25*(1.-smoothstep(.065,.15,length(xy)));
    }
    out.write(half4(source),id);
}
float sunLobe(texture2d<half> glow,float2 uv,int mip){
    constexpr sampler s(filter::linear,mip_filter::nearest,address::clamp_to_zero);
    float radius=.5/float(glow.get_width(mip));
    half sum=0.;
    for(int i=0;i<4;i++){
        float2 offset=float2(i&1,i>>1)*2.-1.;
        sum+=glow.sample(s,uv+offset*radius,level(mip)).r;
    }
    return float(sum)*.25;
}
// A small optical scattering kernel. The world alpha separates open sky
// from the street (all below 32 m), even in an antialiased silhouette.
// Keep the pattern fixed and symmetric to avoid crawling on thin wires.
float skyAperture(texture2d<float> world,float2 uv,float tanHalfFov){
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    float2 size=float2(world.get_width(),world.get_height());
    // Fold neighbouring Gaussian weights into bilinear pairs. This covers
    // all 9x9 pixels at every zoom, without holes at large drawable sizes.
    float sigma=clamp(.0012*size.y/tanHalfFov,1.15,2.7);
    float4 g=exp(-.5*float4(1.,4.,9.,16.)/(sigma*sigma));
    float nearSum=g.x+g.y,farSum=g.z+g.w;
    float inner=1.+g.y/nearSum,outer=3.+g.w/farSum;
    float offset[5]={-outer,-inner,0.,inner,outer};
    float weight[5]={farSum,nearSum,1.,nearSum,farSum};
    float total=1.+2.*(nearSum+farSum);
    float visible=0.;
    for(int j=0;j<5;j++){
        for(int i=0;i<5;i++){
            float2 q=uv+float2(offset[i],offset[j])/size;
            float height=world.sample(s,q,level(0.)).a;
            visible+=weight[i]*weight[j]*saturate((height-32.)/(skyHeight-32.));
        }
    }
    return visible/(total*total);
}
float3 skySpill(float3 c,float2 uv,float3 dir,float bloom,constant AquaFrame& f,
                texture2d<float> world,texture2d<half> a,texture2d<half> b){
    float visible=skyAperture(world,uv,f.upTan.w);
    if(visible<=0.)return c;
    // The cloud directly behind a fine edge supplies its colour. The
    // separate solar bloom already spreads light close to the sun.
    float3 source=saturate(skyLight(dir,f,a,b));
    float light=dot(source,float3(.2126,.7152,.0722));
    float contrast=light-dot(c,float3(.2126,.7152,.0722));
    float gain=.065+.36*smoothstep(.57,.97,light);
    gain*=smoothstep(.06,.48,contrast)*(1.-smoothstep(0.,.15,bloom));
    // Bias the extra response toward dark silhouettes surrounded by sky.
    // A smaller patch drifts downwind across the sky dome, so adjacent
    // stretches of a wire soften in succession without moving the edge.
    float edge=smoothstep(.27,.51,contrast)*smoothstep(.085,.38,visible);
    float t=f.eyeTime.w;
    float slow=noise((dir.xy+.4*dir.z)*3.6+float2(.48,-.31)*t);
    float2 dome=dir.xz*rsqrt(1.+dir.y);
    float drift=noise(dome*11.-float2(.86,-.27)*t);
    float response=mix(.92+.16*slow,.80+.39*slow+.55*drift,edge);
    return mix(c,source,visible*gain*response);
}
