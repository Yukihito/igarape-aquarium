// The fragment stage needs only the eight roots and rigid plate frames.
// D3D already has them in Model. Metal binds the two slices of that packet.
#ifdef __METAL_VERSION__
#define SHELL_INPUTS constant AquaPose *roots [[buffer(6)]], constant float4 *joints [[buffer(7)]],
#define SHELL_PARAMS , constant AquaPose *roots, constant float4 *joints
#define SHELL_ARGS , roots,joints
#define SHELL_ROOT(i) roots[i]
#define SHELL_FRAME(i,j) joints[(i)*AquaPlateCount+(j)]
#else
#define SHELL_PARAMS
#define SHELL_ARGS
#define SHELL_ROOT(i) poses[AquaSwimWakes+(i)]
#define SHELL_FRAME(i,j) plates.frames[i][j]
#endif

// Receiver in model millimetres, +X towards the head. Undo the pitch and
// translation applied by trilobitePose. Blend across the hinges so a stone
// passing underneath never switches abruptly from one shield to the next.
float shellCover(float3 q,float facing,float4 head,float4 trunk,float4 tail){
    float4 plate=mix(trunk,head,smoothstep(5.,22.,q.x));
    plate=mix(plate,tail,smoothstep(5.,22.,-q.x));
    float2 d=q.xy-plate.zw;
    float2 local=float2(dot(d,plate.xy),dot(d,float2(-plate.y,plate.x)));
    // Rounded shields join the seven chest plates at x ~= +/-14 mm.
    // Exclude the open comb of spines. Their thin sun shadows stay separate.
    float front=smoothstep(-14.,14.,local.x);
    float width=mix(20.,23.,front);
    float cap=max(abs(local.x)-14.,0.)*mix(.92,.88,front);
    float edge=length(float2(cap,q.z))-width;
    float gap=7.5-2.*smoothstep(-9.,0.,edge)-local.y;
    // Cosine-weighted sky blocked by a straight rim above a parallel bed.
    // Soften the last millimetres and limit the reach of a finite shell.
    float blur=max(2.5,gap);
    float cover=.5-.5*edge*rsqrt(edge*edge+blur*blur);
    float extent=width*width/(width*width+blur*blur);
    return cover*extent*saturate(facing)*smoothstep(-1.,2.,gap)
           *(1.-smoothstep(12.,26.,edge))*(1.-smoothstep(17.,32.,gap));
}

float3 crawlerLoss(float3 p,float3 n,float3 base,float3 bounce SHELL_PARAMS){
    // Test the eight small bounds up front. Keep plate loads and the
    // shell evaluation out of the unrolled loop over the whole pavement.
    uint nearby=0;
    for(uint i=0;i<AquaCrawlers;i++){
        float4 root=SHELL_ROOT(i).center;
        float3 delta=p-root.xyz;
        if(dot(delta,delta)<.0064*root.w*root.w)nearby|=1u<<i;
    }
    float cover=0.;
#ifndef __METAL_VERSION__
    [loop]
#endif
    while(nearby!=0u){
#ifdef __METAL_VERSION__
        uint i=ctz(nearby);
#else
        uint i=firstbitlow(nearby);
#endif
        nearby&=nearby-1u;
        float4 root=SHELL_ROOT(i).center;
        float3 delta=p-root.xyz;
        float3 along=SHELL_ROOT(i).attitude.xyz,up=SHELL_ROOT(i).pelvic.xyz;
        float3 q=float3(dot(delta,along),dot(delta,up),dot(delta,cross(along,up)))*(1000./root.w);
        cover=max(cover,shellCover(q,dot(n,up),SHELL_FRAME(i,0),SHELL_FRAME(i,AquaPlateCount/2),
                                   SHELL_FRAME(i,AquaPlateCount-1)));
    }
    // As in experiment 13, remove only the estimated diffuse fill. Bound
    // the signed correction from the baked light map. Never eat a sun glint.
    return cover*clamp(.22*base+bounce,.12*base,.27*base);
}
#undef SHELL_FRAME
#undef SHELL_ROOT
