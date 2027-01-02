// Invert project() in metres along the camera ray. The water surface,
// rather than the refracted bed, ends the column of sunlit air.
float airLength(float z,float3 dir,constant AquaFrame& f) {
    float t=depthScale/((z+depthBias)*dot(dir,f.forward.xyz));
    return min(min(t,24.),f.eyeTime.y/max(.0001,-dir.y));
}

// Single scattering in the damp air along the wooded bank. Intersect
// the ray with a soft ellipsoid first so most pixels skip the march.
fragment half2 shafts(Screen in [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                      depth2d<float> wideSun [[texture(28)]],depth2d<float> sceneZ [[texture(1)]],
                      texture2d<half> a [[texture(2)]],texture2d<half> b [[texture(3)]]) {
    constexpr sampler nearest(filter::nearest,address::clamp_to_edge);
    float3 dir=ray(in.uv,f);
    float end=airLength(sceneZ.sample(nearest,in.uv),dir,f);
    float mu=dot(dir,f.light.xyz);
    float3 radius=float3(5.2,3.65,7.9);
    float3 origin=(f.eyeTime.xyz-float3(-4.35,2.1,-7.))/radius;
    float3 axis=dir/radius;
    float inv=1./dot(axis,axis);
    float mid=-dot(origin,axis)*inv;
    float span=sqrt(max(0.,mid*mid+(1.-dot(origin,origin))*inv));
    float lo=max(0.,mid-span),hi=min(end,mid+span);
    if(hi<=lo || mu<=.12)return half2(0.,end);

    // A fixed sub-step phase breaks up bands without sparkling when paused.
    constexpr sampler cmp(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float phase=fract(52.982*fract(dot(in.clip.xy,float2(.06711056,.00583715))));
    constexpr int count=64;
    float step=(hi-lo)/count;
    float3 start=f.eyeTime.xyz+dir*(lo+step*phase);
    float3 q=widePosition(start,f);
    float3 dq=widePosition(start+dir*step,f)-q;
    // A nearby, higher blocker distinguishes a gap in foliage from
    // unobstructed daylight. Distribute this wider probe over the march.
    float2 offset=float2(.22,0.);
    float sum=0.;
    for(int i=0;i<count;i++,q+=dq) {
        float3 p=origin+axis*(lo+step*(i+phase));
        float density=1.-smoothstep(.10,1.,dot(p,p));
        float edge=1.-smoothstep(.81,.995,max(abs(q.x),abs(q.y)));
        float2 uv=q.xy*float2(.5,-.5)+.5;
        float lit=wideSun.sample_compare(cmp,uv,q.z-.0002);
        float cover=1.-wideSun.sample_compare(cmp,uv+offset/float2(8.,20.),q.z-.065);
        offset=float2(-.737369*offset.x-.67549*offset.y,.67549*offset.x-.737369*offset.y);
        sum+=lit*edge*density*(.18+1.18*cover);
    }
    float sun=daylightDome(f.light.xyz,f,a,b).a;
    float forward=smoothstep(.12,.75,mu)*.068/(1.15-mu);
    return half2(sum*step*forward*mix(.4,1.,sun),end);
}

// Upsample from one ray per 3x3 pixels, favouring similar path lengths
// at the silhouettes of branches against the sky.
float shaftLight(float2 uv,float end,texture2d<half> air) {
    constexpr sampler s(filter::nearest,address::clamp_to_edge);
    float2 size=float2(air.get_width(),air.get_height());
    float2 p=uv*size-.5,blend=fract(p);
    float sum=0.,weight=0.;
    for(int i=0;i<4;i++){
        float2 offset=float2(i&1,i>>1);
        float2 sample=float2(air.sample(s,(floor(p)+offset+.5)/size).rg);
        float2 w=mix(1.-blend,blend,offset);
        float dz=(sample.y-end)/(.25+.10*end);
        float tap=w.x*w.y/(1.+dz*dz);
        sum+=tap*sample.x;
        weight+=tap;
    }
    return sum/max(.005,weight);
}
