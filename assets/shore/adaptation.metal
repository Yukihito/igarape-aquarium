// One workgroup meters a centre-weighted 64 x 32 grid. Use the flat
// reflection for water so tiny moving glints never drive the whole image.
// History holds scene time, displayed gain, remaining lag and last target.
kernel void adaptEye(constant AquaFrame& f [[buffer(0)]],device float4& history [[buffer(1)]],
                     constant float2& lens [[buffer(2)]],device float& focusDistance [[buffer(3)]],
                     texture2d<float> world [[texture(0)]],texture2d<float> mirror [[texture(1)]],
                     depth2d<float> sceneZ [[texture(2)]],
                     uint id [[thread_index_in_threadgroup]]){
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    threadgroup float4 sums[256];
    float2 sum=0.;
    for(uint i=id;i<2048;i+=256){
        float2 uv=(float2(i%64,i/64)+.5)/float2(64.,32.);
        float4 scene=world.sample(s,uv,level(0.));
        float3 c=scene.rgb;
        if(scene.a<0.){
            float grazing=saturate(1.+ray(uv,f).y);
            float reflection=.086+.73*grazing*grazing*grazing*grazing;
            float4 reflected=mirror.sample(s,uv,level(0.));
            float3 estimate=reflected.rgb+(1.-reflected.a)*float3(.61,.80,1.);
            c=mix(c,estimate,reflection*smoothstep(0.,.0015,-scene.a));
        }
        float2 p=uv*2.-1.;
        float weight=1./(1.+2.*dot(p,p));
        float luma=clamp(dot(c,float3(.2126,.7152,.0722)),.10,1.);
        sum+=weight*float2(luma,1.);
    }
    // Average optical power over a small patch, not a single moving leaf
    // or wire. When looking beyond the verge, keep a street-scale focus
    // instead of bringing the whole skyline into perfect focus.
    float2 meter=0.;
    if(lens.x==0.){
        float2 p=(float2(id%16,id/16)-7.5)/8.;
        float2 uv=.5+.066*p/float2(f.rightAspect.w,1.);
        constexpr sampler point(filter::nearest,address::clamp_to_edge);
        float z=sceneZ.sample(point,uv,level(0.));
        float power=clamp((z+depthBias)/depthScale,1./4.2,1./.3);
        meter=float2(power,1.)/(1.+3.*dot(p,p));
    }
    sums[id]=float4(sum,meter);
    for(uint stride=128;stride>0;stride>>=1){
        threadgroup_barrier(mem_flags::mem_threadgroup);
        if(id<stride)sums[id]+=sums[id+stride];
    }
    if(id==0){
        if(lens.x>0.)focusDistance=lens.x;
        else {
            float power=sums[0].z/sums[0].w;
            float t=focusDistance>0.?lens.y:1.;
            focusDistance=1./mix(1./max(.25,focusDistance),power,t);
        }
        float light=sums[0].x/sums[0].y;
        // Display-like units. Preserve normal daylight and limit both
        // extremes so a deep shadow stays dark and the sky stays bright.
        float target=1.+.090*(1.-smoothstep(.23,.49,light))-.108*smoothstep(.49,.78,light);
        float now=f.eyeTime.w;
        // Start fully adapted, and freeze even the transient on pause.
        if(history.x<0.){
            history=float4(now,target,0.,target);
        }else if(now>history.x){
            // Rebase the lag on the new target without feeding the extra
            // contrast back into the next frame. Only 5% remains after
            // two seconds looking into light or five looking into shade.
            float lag=history.z+(history.w-target);
            float seconds=lag>0.?2.:5.;
            lag*=exp(log(.05)*(now-history.x)/seconds);
            // Double the transient for ordinary changes of view. Limit
            // the extra gain on extreme cuts to protect highlight detail.
            float gain=target+lag+clamp(lag,-.11,.11);
            history=float4(now,gain,lag,target);
        }
    }
}
