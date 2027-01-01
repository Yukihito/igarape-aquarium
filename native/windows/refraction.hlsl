// Downward DXR experiment. The ordinary image supplies the water mask only.
// @TRACE_VIEWS
struct BedOutput {
    float4 colour : SV_Target0;
    float4 shift : SV_Target1;
};
uint3 bedTriangle(uint base,uint primitive) {
    uint i=3*(base+primitive);
    return uint3(faces[i],faces[i+1],faces[i+2]);
}
Surface bedVertex(uint i,bool animal) {
    if(animal)return deform(mesh[i]);
    return street(mesh[i]);
}
Surface bedSurface(uint3 tri,float2 bary,float3 position,bool animal) {
    Surface a=bedVertex(tri.x,animal), b=bedVertex(tri.y,animal), c=bedVertex(tri.z,animal);
    float3 w=float3(1.-bary.x-bary.y,bary);
    Surface v=a;
    v.world=position;
    v.normal=w.x*a.normal+w.y*b.normal+w.z*c.normal;
    v.uv=w.x*a.uv+w.y*b.uv+w.z*c.uv;
    v.local=w.x*a.local+w.y*b.local+w.z*c.local;
    v.trunkAxis=w.x*a.trunkAxis+w.y*b.trunkAxis+w.z*c.trunkAxis;
    v.tint=w.x*a.tint+w.y*b.tint+w.z*c.tint;
    v.restNormalId=w.x*a.restNormalId+w.y*b.restNormalId+w.z*c.restNormalId;
    v.compression=w.x*a.compression+w.y*b.compression+w.z*c.compression;
    return v;
}

// The closest transparent membrane and the opaque surface behind it can
// arrive in either order during traversal. Do not terminate on a fin.
float4 bedRay(float3 start,float3 direction,float4 fallback,float2 oldUV,out float4 info) {
    RayDesc beam;
    beam.Origin=start;
    beam.Direction=direction;
    beam.TMin=.00001;
    beam.TMax=4.;
    RayQuery<RAY_FLAG_NONE> q;
    q.TraceRayInline(world,RAY_FLAG_NONE,255,beam);
    float tFilm=beam.TMax;
    uint3 filmTri=0;
    float2 filmBary=0.;
    while(q.Proceed()) {
        if(q.CandidateType()!=CANDIDATE_NON_OPAQUE_TRIANGLE)continue;
        uint3 tri=bedTriangle(q.CandidateInstanceID(),q.CandidatePrimitiveIndex());
        float2 b=q.CandidateTriangleBarycentrics();
        if(q.CandidateInstanceIndex()==2){
            float2 tc=(1.-b.x-b.y)*mesh[tri.x].uv+b.x*mesh[tri.y].uv+b.y*mesh[tri.z].uv;
            if(leavesMap.SampleLevel(waterSampler,tc,0).a<.51)continue;
        }else if(freeBlade(mesh[tri.x].material) || mesh[tri.x].material==ShorePikaia){
            if(q.CandidateTriangleRayT()<tFilm){
                tFilm=q.CandidateTriangleRayT();
                filmTri=tri;
                filmBary=b;
            }
            continue;
        }
        q.CommitNonOpaqueTriangleHit();
    }
    info=float4(0,0,1./255.,1.);
    if(q.CommittedStatus()!=COMMITTED_TRIANGLE_HIT)return fallback;
    uint3 idx=bedTriangle(q.CommittedInstanceID(),q.CommittedPrimitiveIndex());
    float t=q.CommittedRayT();
    bool animal=q.CommittedInstanceIndex()==3;
    Surface v=bedSurface(idx,q.CommittedTriangleBarycentrics(),start+t*direction,animal);
    float3 rgb;
    if(animal)rgb=shell(v).rgb;
    else if(v.kind==ShorePavement)rgb=liveRoad(v).rgb;
    else if(q.CommittedInstanceIndex()==2)rgb=foliage(v,leavesMap.SampleLevel(waterSampler,v.uv,0),f,shadow);
    else rgb=streetColor(v,false).rgb;
    if(tFilm<t) {
        Surface fin=bedSurface(filmTri,filmBary,start+tFilm*direction,true);
        float4 tissue=shell(fin);
        rgb=lerp(rgb,tissue.rgb,saturate(tissue.a));
    }
    // Project the nearest physical hit into the old, apparent-depth image.
    // Compare to the coordinate actually used by the old water pass.
    float3 hit=start+min(t,tFilm)*direction;
    float4 clip=submergedClip(hit,f);
    float2 uv=.5+float2(.5,-.5)*clip.xy/max(.00001,clip.w);
    float offset=length((uv-oldUV)*float2(3840,2160));
    info=float4(offset*4.,-hit.y*500.,(animal || tFilm<t)?3.:2.,255.)/255.;
    return float4(rgb,v.world.y);
}

BedOutput refractBed(Screen screen) {
    BedOutput result=(BedOutput)0;
    float4 scene=sceneColor.Load(int3(screen.clip.xy,0));
    float3 dir=ray(screen.uv,f);
    float distanceToSurface=-f.eyeTime.y/min(-.001,dir.y);
    float2 p=f.eyeTime.xz+dir.xz*distanceToSurface;
    float3 origin=float3(p.x,0.,p.y);
    float2 slope=contactWaves(p,f,shoreMap).xy+windSample(p,f,slopes,shoreMap,waveTable,false).xy;
    float3 normal=flatSurface ? float3(0,1,0) : normalize(float3(slope.x,1.,slope.y));
    // 1 / (4/3) matches the index implicit in submergedClip (n*n-1 = .7778).
    float3 through=refract(dir,normal,.75);
    float3 dx=ddx(origin),dy=ddy(origin),tx=ddx(through),ty=ddy(through);
    if(scene.a>=0. || dir.y>=-.001) {
        // A neighbouring water pixel can sample this point in the focus filter.
        result.colour=scene;
        return result;
    }
    float2 bend=float2(dot(slope,f.rightAspect.xz),dot(slope,f.upTan.xz));
    float2 scale=float2(1./f.rightAspect.w,-1.)*(.5/f.upTan.w);
    float2 bent=screen.uv+bend*scale*scene.a/max(distanceToSurface,.14)*.57;
    float2 oldUV=sceneColor.SampleLevel(waterSampler,bent,0).a<0. ? saturate(bent) : screen.uv;
    static const float2 offsets[4]={float2(-.125,-.375),float2(.375,-.125),
                                    float2(-.375,.125),float2(.125,.375)};
    [loop] for(uint i=0;i<raysPerPixel;i++) {
        float2 d=raysPerPixel==1 ? float2(0,0) : offsets[i];
        float4 info;
        result.colour+=bedRay(origin+d.x*dx+d.y*dy,normalize(through+d.x*tx+d.y*ty),scene,oldUV,info);
        if(i==0)result.shift=info;
    }
    result.colour/=float(raysPerPixel);
    return result;
}
