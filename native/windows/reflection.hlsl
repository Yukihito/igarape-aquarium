// The incoming segment ends on the same plane as the existing water pass.
// A reflected ray starts *there*, not at the virtual camera of the flat mirror.
// @TRACE_VIEWS
uint3 reflectedFace(uint base, uint tri) {
    uint i=3*(base+tri);
    return uint3(faces[i],faces[i+1],faces[i+2]);
}

float4 streetRay(float3 origin,float3 outgoing) {
    if(outgoing.y<=0.)return 0.;
    RayDesc beam;
    beam.Origin=origin;
    beam.Direction=outgoing;
    beam.TMin=.00025;
    beam.TMax=400.;
    RayQuery<RAY_FLAG_NONE> q;
    q.TraceRayInline(world,RAY_FLAG_NONE,255,beam);
    while(q.Proceed()) {
        if(q.CandidateType()==CANDIDATE_NON_OPAQUE_TRIANGLE) {
            uint3 tri=reflectedFace(q.CandidateInstanceID(),q.CandidatePrimitiveIndex());
            float2 b=q.CandidateTriangleBarycentrics();
            float2 tc=(1-b.x-b.y)*mesh[tri.x].uv+b.x*mesh[tri.y].uv+b.y*mesh[tri.z].uv;
            if(leavesMap.SampleLevel(waterSampler,tc,0).a>=.49)q.CommitNonOpaqueTriangleHit();
        }
    }
    if(q.CommittedStatus()!=COMMITTED_TRIANGLE_HIT)return 0.;
    uint3 idx=reflectedFace(q.CommittedInstanceID(),q.CommittedPrimitiveIndex());
    float2 bary=q.CommittedTriangleBarycentrics();
    float3 w=float3(1.-bary.x-bary.y,bary);
    Surface a=street(mesh[idx.x]), b=street(mesh[idx.y]), c=street(mesh[idx.z]);
    Surface v=a;
    v.world=origin+outgoing*q.CommittedRayT();
    v.uv=w.x*a.uv+w.y*b.uv+w.z*c.uv;
    v.normal=w.x*a.normal+w.y*b.normal+w.z*c.normal;
    v.local=w.x*a.local+w.y*b.local+w.z*c.local;
    v.trunkAxis=w.x*a.trunkAxis+w.y*b.trunkAxis+w.z*c.trunkAxis;
    v.tint=w.x*a.tint+w.y*b.tint+w.z*c.tint;
    if(q.CommittedInstanceIndex()==2){
        float4 leaf=leavesMap.SampleLevel(waterSampler,v.uv,0);
        return float4(foliage(v,leaf,f,true,shadow),1.);
    }
    return streetColor(v,true);
}

float4 reflectStreet(Screen screen):SV_Target {
    float3 dir=ray(screen.uv,f);
    float distanceToSurface=-f.eyeTime.y/min(-.001,dir.y);
    float3 origin=float3(f.eyeTime.xz+dir.xz*distanceToSurface,0.).xzy;
    float2 p=origin.xz;
    float2 wake=contactWaves(p,f,shoreMap).xy;
    float2 wind=windSample(p,f,slopes,shoreMap,waveTable,false).xy;
    float2 slope=wind+wake;
    float3 outgoing=reflect(dir,normalize(float3(slope.x,1.,slope.y)));
    // Linearize each pixel's footprint in both origin and direction. Samples
    // stay fixed in the pixel over time, even when a ripple sweeps through.
    float3 dx=ddx(origin),dy=ddy(origin);
    float3 rx=ddx(outgoing),ry=ddy(outgoing);
    if(dir.y>=-.001 || sceneColor.Load(int3(screen.clip.xy,0)).a>=0.)return 0.;
    static const float2 offsets[4]={float2(-.125,-.375),float2(.375,-.125),
                                    float2(-.375,.125),float2(.125,.375)};
    float4 result=0.;
    [loop] for(uint i=0;i<raysPerPixel;i++){
        float2 d=raysPerPixel==1 ? float2(0,0) : offsets[i];
        result+=streetRay(origin+dx*d.x+dy*d.y,normalize(outgoing+rx*d.x+ry*d.y));
    }
    return result/float(raysPerPixel);
}
