// A thin layer of drifting air across the sightline to the distant flats.
// Sample it in world space so a pan doesn't drag the ripples along.
float2 skylineRefraction(float2 uv,float3 dir,float z,constant AquaFrame& f,
                         depth2d<float> sceneZ){
    float axial=dot(dir,f.forward.xyz);
    if(dir.y<.01 || dir.y>.24 || (z+depthBias)*axial>depthScale/105.)return uv;
    float3 p=f.eyeTime.xyz+dir*62.;
    float t=f.eyeTime.w;
    float2 a=float2(dot(p.xz,float2(.84,.54)),p.y);
    float2 b=float2(dot(p.xz,float2(-.54,.84)),p.y);
    float2 drift=1.42*(noise3(a*float2(.65,1.45)-t*float2(.63,.49)).xy-.5)
                +.78*(noise3(b*float2(1.51,3.18)+t*float2(.86,-1.37)).yz-.5);
    float2 size=float2(sceneZ.get_width(),sceneZ.get_height());
    float2 offset=drift*float2(.46,1.)*min(.68,.00038*size.y/f.upTan.w);

    // Check all four texels of the displaced bilinear footprint. Reversed
    // Z selects the nearest one, including a wire silhouetted on the roof.
    constexpr sampler nearest(address::clamp_to_edge,filter::nearest);
    float4 depths=sceneZ.gather(nearest,uv+offset/size);
    float closest=max(z,max(max(depths.x,depths.y),max(depths.z,depths.w)));
    if(closest==0.)return uv;
    float distance=depthScale/((closest+depthBias)*axial);
    float strength=smoothstep(105.,191.,distance)*smoothstep(.01,.05,dir.y);
    return uv+offset*strength/size;
}

// Four symmetric bilinear taps form a normalized 3x3 binomial filter.
// In the direct view use only RGB, keeping physical height unfiltered.
// In reflections, filter coverage and premultiplied colour together.
float4 focusDetail(texture2d<float> image,float2 uv,float4 center,float amount){
    if(amount<=0.)return center;
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    float2 d=.5/float2(image.get_width(),image.get_height());
    float2 e=float2(d.x,-d.y);
    float4 sum=image.sample(s,uv+d)+image.sample(s,uv-d)
              +image.sample(s,uv+e)+image.sample(s,uv-e);
    return mix(center,.25*sum,amount);
}
// Where ripples compress the image, integrate over the screen pixel's
// projected footprint instead of picking one point on a distant wire.
float4 reflectionDetail(texture2d<float> image,float2 uv,float focus){
    constexpr sampler s(filter::linear,mip_filter::linear,address::clamp_to_edge,max_anisotropy(4));
    float2 dx=dfdx(uv),dy=dfdy(uv);
    float4 center=image.sample(s,uv,gradient2d(dx,dy));
    float2 size=float2(image.get_width(),image.get_height());
    float span=max(length(dx*size),length(dy*size));
    if(span>=2.)return center;
    return focusDetail(image,uv,center,focus*(1.-smoothstep(.85,2.,span)));
}
float4 finishFrame(float3 c,uint2 pixel,constant AquaFrame& f){
    if(f.light.w>0.){
        float luminance=dot(saturate(c),float3(.2126,.7152,.0722));
        c+=f.light.w*filmGrain(pixel,f.eyeTime.w,luminance);
    }
    return float4(saturate(c),1.);
}

// Scale depth blur in both the street and its reflection, independently
// of the eye's small, time-varying focus drift.
constant float depthBlurStrength=.85;
