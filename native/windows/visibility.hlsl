
// Match visibility.rs. Model contains the snapped sun centre; the two camera
// tests use only unsnapped fields. Keep arithmetic ordered near clip planes.
bool keepBlock(uint blockId, uint viewId) {
    float4 a=cullBoxes[2*blockId], b=cullBoxes[2*blockId+1];
    if(a.w<0.)return true;
    precise float3 c=a.xyz, h=b.xyz;
    if(a.w>0.) {
        float4 root=poses[uint(a.w)-1].center;
        c=root.xyz;
        h=(root.w*b.w).xxx;
    }
    if(viewId==AquaViewShadow) {
        precise float2 shear=f.light.xz*(1./f.light.y);
        precise float2 d=abs(c.xz-f.lightRight.xz-shear*c.y);
        precise float2 extent=h.xz+abs(shear)*h.y;
        return all(d<=f.lightRight.w+extent+.001);
    }
    if(viewId==AquaViewMirror) {
        if(c.y+h.y<-.001)return false;
        c.y=-c.y;
    } else {
        precise float extra=max(0.,-c.y-h.y)*.5;
        c.y+=extra;
        h.y+=extra;
    }
    precise float3 y=f.forward.xyz*f.upTan.w, x=y*f.rightAspect.w;
    precise float3 d=c-f.eyeTime.xyz;
    [unroll] for(uint i=0;i<4;i++) {
        precise float3 axis=i<2?f.rightAspect.xyz:f.upTan.xyz;
        precise float3 n=(i<2?x:y)+((i&1)?-axis:axis);
        precise float3 u=n*d, v=abs(n)*h;
        precise float distanceToPlane=(u.x+u.y+u.z)+(v.x+v.y+v.z);
        if(distanceToPlane<-.001)return false;
    }
    return true;
}

// One group per view and material interval. A lane tests up to 16 adjacent
// blocks. Compact the *transitions* in order, not one draw per visible block.
// This preserves alpha order and merges runs across lane boundaries.
groupshared uint offsets[256];
groupshared uint cuts[4097];

[numthreads(256,1,1)]
void chooseDraws(uint lane:SV_GroupIndex, uint3 gid:SV_GroupID) {
    uint4 job=cullJobs[gid.x+1]; // view, start, stop, word offset
    uint stride=cullJobs[0].x;
    uint first=job.y/stride, count=(job.z+stride-1)/stride-first;
    uint batch=max(1u,(count+255)/256);
    uint base=lane*batch;
    uint bits=0;
    [loop] for(uint k=0;k<batch && base+k<count;k++)
        if(keepBlock(first+base+k,job.x))bits|=1u<<k;
    offsets[lane]=bits;
    GroupMemoryBarrierWithGroupSync();
    uint previous=lane==0?0:offsets[(lane+255)&255]>>(batch-1);
    uint changes=(bits^((bits<<1)|previous))&((1u<<batch)-1);
    uint total=countbits(changes);
    GroupMemoryBarrierWithGroupSync();
    offsets[lane]=total;
    // Inclusive scan. No assumptions about hardware subgroup width.
    [unroll] for(uint stepSize=1;stepSize<256;stepSize*=2) {
        GroupMemoryBarrierWithGroupSync();
        uint add=lane>=stepSize?offsets[(lane-stepSize)&255]:0;
        GroupMemoryBarrierWithGroupSync();
        offsets[lane]+=add;
    }
    GroupMemoryBarrierWithGroupSync();
    uint at=offsets[lane]-total;
    while(changes!=0) {
        uint idx=first+base+firstbitlow(changes);
        cuts[at++]=clamp(idx*stride,job.y,job.z);
        changes&=changes-1;
    }
    uint edges=offsets[255];
    if(lane==0)cuts[edges]=job.z; // close the last run if still visible
    GroupMemoryBarrierWithGroupSync();
    uint draws=(edges+1)/2;
    if(lane==0)cullArgs[job.w]=draws;
    for(uint j=lane;j<draws;j+=256) {
        uint start=cuts[2*j], end=cuts[2*j+1];
        uint dest=job.w+1+5*j;
        cullArgs[dest]=end-start;
        cullArgs[dest+1]=1;
        cullArgs[dest+2]=start;
        cullArgs[dest+3]=0;
        cullArgs[dest+4]=0;
    }
}
