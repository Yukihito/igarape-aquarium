// @TRACE_VIEWS
// Local differential irradiance. Keep the broad baked fill, replacing a
// fraction of a neutral neighbourhood by light returned on the current pose.
// Instance masks: 1 static, 2 animals. No recursion through the water lens.
static const uint returnLight=1, blockLight=2, neutralDetail=4;
static const float reach=.16;
float3 gatherDir(float3 n, uint i, float spin) {
    // Cosine-weighted solid angle, one stratum per equal area of the disk.
    float r2=(float(i)+.5)/float(raysPerPixel);
    float a=spin+float(i)*2.39996323;
    float3 u=normalize(cross(n,abs(n.y)<.95?float3(0,1,0):float3(0,0,1)));
    return n*sqrt(1.-r2)+sqrt(r2)*(cos(a)*u+sin(a)*cross(n,u));
}
float spinAt(float2 pixel){
    // Same pattern on every frame. Never seed it with animation time.
    return 6.2831853*frac(52.982*frac(dot(floor(pixel),float2(.06711056,.00583715))));
}

float3 localReturn(float3 p,float3 d) {
    RayDesc r={p,.00006,d,reach};
    RayQuery<RAY_FLAG_FORCE_OPAQUE> hit;
    hit.TraceRayInline(world,RAY_FLAG_NONE,1,r);
    while(hit.Proceed()){}
    if(hit.CommittedStatus()!=COMMITTED_TRIANGLE_HIT)return 0.;
    uint j=3*(hit.CommittedInstanceID()+hit.CommittedPrimitiveIndex());
    AquaVertex a=mesh[faces[j]],b=mesh[faces[j+1]],c=mesh[faces[j+2]];
    float2 uv=hit.CommittedTriangleBarycentrics();
    float3 w=float3(1.-uv.x-uv.y,uv);
    float3 n=normalize(w.x*a.normal+w.y*b.normal+w.z*c.normal);
    n=dot(n,d)>0.?-n:n;
    float t=hit.CommittedRayT();
    float3 q=p+t*d;
    float2 st=w.x*a.uv+w.y*b.uv+w.z*c.uv;
    float3 albedo=w.x*a.tint+w.y*b.tint+w.z*c.tint;
    if(a.material==ShoreLitter || a.material==ShoreStone || a.material==ShoreGrit){
        if(a.material==ShoreLitter)
            albedo*=max(fallen.SampleLevel(edgeSampler,st,3.).rgb,float3(.22,.162,.064));
        if((indirectFlags&neutralDetail)!=0)
            albedo=dot(albedo,float3(.2126,.7152,.0722)).xxx;
    }else if(a.material==ShorePavement || a.material==ShoreSoil){
        // Low-frequency material proxies. Don't differentiate texture
        // coordinates across unrelated ray hits.
        float3 sand=siltMean+.45*(silt.SampleLevel(groundTile,q.xz/.74,5.).rgb-siltMean);
        albedo=lerp(roadMean,sand,smoothstep(.001,.016,min(st.x,st.y)));
    }else return 0.;
    float sun=saturate(dot(n,f.light.xyz))*(1.-shade(q,n,false,shadow,f));
    float3 incoming=albedo*(float3(.35,.40,.48)+sun*float3(1.,.95,.83));
    // Differential against a mid-tone patch of wet ground. Negative
    // values remove some fill in shaded recesses. Fade back to the probes.
    return (incoming-float3(.48,.44,.37))*(1.-smoothstep(.018,reach,t));
}

float3 movingFill(Surface v,float3 n,float3 base,float tissue){
    if((indirectFlags&returnLight)==0)return 0.;
    float3 sum=0.;
    float spin=spinAt(v.clip.xy);
    [loop] for(uint i=0;i<raysPerPixel;i++){
        // Include the lower face of thin membranes. The second lobe
        // faces the bed, as in the original six-direction interpolation.
        float3 d=gatherDir(n,i,spin);
        sum+=localReturn(v.world,d)*(1.-tissue);
        sum+=localReturn(v.world,gatherDir(float3(0,-1,0),i,spin))*tissue;
    }
    return base*.45*sum/float(raysPerPixel);
}

float shelter(Surface v) {
    if((indirectFlags&blockLight)==0 || v.world.y>.002)return 0.;
    // Conservative broad phase around the three swimmer and eight
    // crawler roots. Limit short visibility rays to the water near them.
    float closest=1.;
    [unroll] for(uint k=0;k<AquaSwimWakes+AquaCrawlers;k++){
        float3 delta=poses[k].center.xyz-v.world;
        closest=min(closest,dot(delta,delta)/(k<AquaSwimWakes?.25:.09));
    }
    if(closest>=1.)return 0.;
    float3 n=normalize(v.normal);
    float spin=spinAt(v.clip.xy), sum=0.;
    [loop] for(uint i=0;i<raysPerPixel;i++){
        RayDesc ray={v.world+n*.00005,.00003,gatherDir(n,i,spin),reach};
        RayQuery<RAY_FLAG_FORCE_OPAQUE> q;
        q.TraceRayInline(world,RAY_FLAG_NONE,3,ray);
        while(q.Proceed()){}
        if(q.CommittedStatus()!=COMMITTED_TRIANGLE_HIT || q.CommittedInstanceIndex()!=3)continue;
        uint j=3*(q.CommittedInstanceID()+q.CommittedPrimitiveIndex());
        float transmission=freeBlade(mesh[faces[j]].material)?.58:0.;
        sum+=(1.-transmission)*(1.-smoothstep(.003,reach,q.CommittedRayT()));
    }
    return (1.-smoothstep(.80,1.,closest))*sum/float(raysPerPixel);
}

