float4 backdropColor(Screen s,AQUA_FRAME f){
    float2 p=(s.uv-.5)*float2(f.rightAspect.w/f.upTan.w,1.)+float2(.04,.09);
    float glow=exp(-3.9*dot(p,p));
    float3 ink=mix(float3(.043,.057,.071),float3(.172,.209,.231),glow);
    float3 paper=mix(float3(.755,.747,.721),float3(.969,.965,.935),glow);
    return float4(mix(ink,paper,f.focus.x),1.);
}

#ifdef __METAL_VERSION__
#define mountCrawler(p,n,a,body) trilobitePose(p,n,a,body,feet,plates)
#else
#define mountCrawler(p,n,a,body) trilobitePose(p,n,a,body)
#endif
#ifdef __METAL_VERSION__
Surface specimenPose(AquaVertex a,constant AquaFrame& f,constant AquaPose *poses,constant AquaFeet& feet,constant AquaPlates& plates){
#else
Surface specimenPose(AquaVertex a){
#endif
    // Only the animated Anomalocaris mount also shows its prey.
    // Collapse unselected triangles in both the colour and shadow passes.
    bool animated=f.forward.w!=0.;
    bool hunt=animated && f.focus.z==0. && (a.animal==0. || a.material==ShorePikaia);
    if(!hunt){
        float3 p=a.position,n=a.normal;
        if(f.focus.w>0. && (a.animal==f.focus.z || a.material==ShoreStone)){
            AquaPose body=poses[AquaSwimWakes];
            float3 up=body.pelvic.xyz,forward=body.attitude.xyz;
            float3 heading=normalize(float3(forward.x,0,forward.z));
            float3x3 mount=transpose(float3x3(heading,float3(0,1,0),cross(heading,float3(0,1,0))));
            if(a.material==ShoreStone){
                p=applyBasis(mount,(p-body.center.xyz));
                n=applyBasis(mount,n);
            }else{
                mountCrawler(p,n,a,body);
                float3x3 tilt=applyBasis(mount,float3x3(forward,up,cross(forward,up)));
                p=applyBasis(tilt,p);
                n=applyBasis(tilt,n);
            }
            p.y+=body.pelvic.w;
        }else if(a.animal!=f.focus.z)p=0.;
        else if(animated && a.material==ShorePikaia)pikaiaPose(p,n,float2(a.uv),f.eyeTime.w,0.,0.);
        else if(animated && a.animal==float(AquaSwimWakes)){
            AquaPose body=poses[AquaSwimWakes];
            mountCrawler(p,n,a,body);
            p.y+=body.pelvic.w;
        }
        Surface result={float4(0,0,0,0),p*f.focus.y,n,float3(a.tint),float3(a.position),materialUV(a),
                a.material,half4(float4(float3(a.normal),a.animal)),half(0.),half3(1,0,0)};
        return result;
    }
#ifdef __METAL_VERSION__
    Surface v=deform(a,poses,f);
#else
    Surface v=deform(a);
#endif
    // Cancel travel and heading while keeping the flex of the spine.
    float3 along=normalize(float3(poses[0].attitude.x,0,poses[0].attitude.z));
    float3 up=float3(0,1,0);
    float3x3 inv=transpose(float3x3(along,up,cross(along,up)));
    v.world=applyBasis(inv,(v.world-poses[0].center.xyz));
    v.normal=applyBasis(inv,v.normal);
    v.trunkAxis=half3(applyBasis(inv,float3(v.trunkAxis)));
    return v;
}
float3 specimenLightPosition(float3 p,AQUA_FRAME f){
    return float3(dot(p,f.lightRight.xyz)/.245,dot(p,f.lightUp.xyz)/.245,.5-dot(p,f.light.xyz)*1.8);
}
float4 tissueSun(float3 world,AQUA_FRAME f){
    float3 q=specimenLightPosition(world,f);
    return float4(q.xy*float2(.5,-.5)+.5,q.z,1.8);
}
#undef mountCrawler
Surface projectSpecimen(Surface v,AQUA_FRAME f){
    float3 d=v.world-f.eyeTime.xyz;
    v.clip=float4(dot(d,f.rightAspect.xyz)/f.rightAspect.w,dot(d,f.upTan.xyz)/f.upTan.w,
        .5-dot(v.world,f.forward.xyz)*1.8,1.);
    return v;
}
#ifdef __METAL_VERSION__
float4 shadeSpecimen(Surface v,AQUA_FRAME f,texture2d<float> pigment,depth2d<float> shadow){
#else
float4 shadeSpecimen(Surface v,AQUA_FRAME f,Texture2D pigment,Texture2D<float> shadow){
#endif
    float3 view=f.forward.xyz,light=f.light.xyz,n=normalize(v.normal);
    if(v.kind!=ShorePikaia && dot(n,view)<0.)n=-n;
#ifdef __METAL_VERSION__
    constexpr sampler pcf(filter::linear,compare_func::less_equal,address::clamp_to_edge);
#endif
    float3 q=specimenLightPosition(v.world+n*.00027,f);
    float2 uv=q.xy*float2(.5,-.5)+.5;
    float visible=0.;
    for(int j=-1;j<=1;j++) for(int i=-1;i<=1;i++){
#ifdef __METAL_VERSION__
        visible+=shadow.sample_compare(pcf,uv+float2(i,j)/float(shadow.get_width()),q.z-.00068);
#else
        visible+=shadow.SampleCmpLevelZero(pcf,uv+float2(i,j)/2048.,q.z-.00068);
#endif
    }
    float shadeAmount=1.-visible/9.,alpha=1.;
    float3 c;
    if(v.kind==ShoreStone){
        float3 mm=(v.local-float3(-3.,0.,.6))*1000.;
        float grit=.47*shellNoise(mm*.36)+.31*shellNoise(mm*1.8)+.22*shellNoise(mm*5.1);
        c=float3(.36,.34,.30)*(.42+.72*saturate(dot(n,light)))*(.53+.94*grit);
    }else if(trilobitePart(v)){
        c=trilobiteColor(v,n,view,light,pigment);
    }else if(v.kind==ShorePikaia)c=pikaiaColor(v,n,view,light,alpha);
    else c=radiodontColor(v,n,view,light,pigment,f,shadow,false,alpha,shadeAmount);
    float rim=pow(1.-saturate(dot(n,view)),3.)*saturate(.42+.58*dot(n,f.rightAspect.xyz));
    c=c*(1.08-.32*shadeAmount)+float3(.075,.105,.134)*rim;
    return float4(c,alpha);
}
