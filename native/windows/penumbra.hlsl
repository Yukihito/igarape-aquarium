// @TRACE_VIEWS
// The existing membrane pass accounts for transmission through the free
// blades. Keep their roots opaque, as in creatureSun.
bool blocksSun(float3 p, float3 d) {
    RayDesc beam;
    beam.Origin=p;
    beam.Direction=d;
    beam.TMin=.000025;
    beam.TMax=400.;
    RayQuery<RAY_FLAG_ACCEPT_FIRST_HIT_AND_END_SEARCH> q;
    q.TraceRayInline(world,RAY_FLAG_NONE,255,beam);
    while(q.Proceed()) {
        if(q.CandidateType()!=CANDIDATE_NON_OPAQUE_TRIANGLE)continue;
        uint start=3*(q.CandidateInstanceID()+q.CandidatePrimitiveIndex());
        AquaVertex a=mesh[faces[start]];
        // Only the cutout cards and animal groups are non-opaque.
        if(q.CandidateInstanceIndex()==2) {
            float2 b=q.CandidateTriangleBarycentrics();
            float2 uv=(1.-b.x-b.y)*a.uv+b.x*mesh[faces[start+1]].uv+b.y*mesh[faces[start+2]].uv;
            if(leavesMap.SampleLevel(waterSampler,uv,0).a<.51)continue;
        } else if(freeBlade(a.material))continue;
        q.CommitNonOpaqueTriangleHit();
    }
    return q.CommittedStatus()==COMMITTED_TRIANGLE_HIT;
}

float sunCoverage(Surface v) {
    // The control goes through the same compiler, vertex shader and material.
    if(raysPerPixel==0)return shade(v.world,normalize(v.normal),false,shadow,f);
    float3 sun=normalize(f.light.xyz);
    float3 p=v.world+float3(0,.00004,0);
    if(raysPerPixel==1)return blocksSun(p,sun)?1.:0.;
    float3 axis=normalize(cross(sun,float3(0,1,0)));
    float3 up=cross(axis,sun);
    // Stratify in area across a 0.53 degree solar disc. Rotate per pixel,
    // not per frame: a stationary scene must not shimmer when paused.
    uint2 xy=uint2(v.clip.xy);
    uint hash=xy.x*0x9e3779b9u+xy.y*0x85ebca6bu;
    hash=(hash^(hash>>16))*0x7feb352du;
    hash^=hash>>15;
    float phase=float(hash&65535u)*(6.2831853/65536.);
    uint n=0;
    [loop] for(uint i=0;i<raysPerPixel;i++) {
        float angle=phase+float(i)*2.39996323;
        float r=.00462516*sqrt((float(i)+.5)/float(raysPerPixel));
        float3 dir=normalize(sun+r*(cos(angle)*axis+sin(angle)*up));
        if(blocksSun(p,dir))n++;
    }
    return float(n)/float(raysPerPixel);
}
