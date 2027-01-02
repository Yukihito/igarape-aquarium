// Direct sunlight reflected by a moving surface. The fine ripples are
// below the resolution of the shared wind field; resolve them only in
// the narrow angular neighbourhood of the sun.
float sunGlints(float2 p,float3 dir,float2 slope,float3 reflected,float activity,
                float openSky,constant AquaFrame& f,texture2d<half> a,
                texture2d<half> b,depth2d<float> sunMap STREET_SUN){
    float3 sun=f.light.xyz;
    float3 delta=reflected-sun;
    float separation=dot(delta,delta);
    float2 dx=dfdx(p),dy=dfdy(p);
    if(separation>.04)return 0.;

    // Use the light path at water level, not the shadow on the bed.
    float3 q=shadowPosition(float3(p.x,0.,p.y),f);
    constexpr sampler test(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float lit=sunMap.sample_compare(test,q.xy*float2(.5,-.5)+.5,q.z-.00022);
    float2 limit=abs(widePosition(float3(p.x,0.,p.y),f).xy);
    float edge=smoothstep(.9,.99,max(limit.x,limit.y));
    float3 surfacePoint=float3(p.x,0.,p.y);
    float blend=sunBlend(max(abs(q.x),abs(q.y)));
    if(blend>0.)lit=mix(lit,1.-streetShade(surfacePoint,f,wideSun,0.),blend);
    float light=mix(lit,openSky,edge)*daylightDome(sun,f,a,b).a;
    if(light<=.001)return 0.;

    // Gravity-capillary dispersion in metres (14–27 mm). Short oblique
    // crests run through the longer wind packets and travelling wakes.
    constexpr float4 kx=float4(214.,307.,181.,402.);
    constexpr float4 kz=float4(-91.,46.,-326.,195.);
    const float4 k=sqrt(kx*kx+kz*kz);
    const float4 omega=sqrt(k*(9.81+.000073*k*k));
    float4 phase=kx*p.x+kz*p.y-omega*f.eyeTime.w+float4(.7,4.3,1.6,5.2);
    float4 stepX=kx*dx.x+kz*dx.y,stepY=kx*dy.x+kz*dy.y;
    float4 gain=1.-smoothstep(1.25,3.14,max(abs(stepX),abs(stepY)));
    float4 weight=activity*float4(.014,.012,.011,.008)*gain/k;
    // Approximate a short exposure. Fast moving glints should leave a
    // faint streak instead of jumping between unrelated bright pixels.
    float sum=0.;
    #pragma unroll
    for(int i=-1;i<=1;++i){
        float4 wave=weight*sin(phase+omega*(float(i)*.004));
        float2 facet=slope+float2(dot(kx,wave),dot(kz,wave));
        float3 difference=reflect(dir,normalize(float3(facet.x,1.,facet.y)))-sun;
        float d2=dot(difference,difference);
        // Small solar image softened by the lens, with a fainter halo.
        float core=1.55*exp(-d2*23500.);
        float spill=.185*exp(-d2*1750.);
        sum+=(core+spill)*(i==0?.46:.27);
    }
    return light*(sum+.042*exp(-separation*230.));
}

fragment float4 water(Screen in [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                      constant AquaWindPacket* packets [[buffer(7)]],
                      constant AquaWaves& steps [[buffer(2)]],
                      constant AquaWake *wakes [[buffer(3)]],
                      constant float2& exposure [[buffer(4)]],
                      constant float& focusMix [[buffer(5)]],
                      constant float& focusDistance [[buffer(6)]],
                      texture2d<float> world [[texture(0)]],texture2d<float> mirror [[texture(1)]],
                      texture2d<half> a [[texture(2)]],texture2d<half> b [[texture(3)]],
                      texture2d<half> air [[texture(4)]],depth2d<float> sceneZ [[texture(5)]],
                      texture2d<half> glow [[texture(6)]],texture2d<half> slope [[texture(7)]],
                      texture2d<float> line [[texture(8)]],
                      depth2d<float> sunMap [[texture(9)]],depth2d<float> wideSun [[texture(28)]],
                      constant AquaSiltCloud& mud [[buffer(8)]],constant float4 *mudShape [[buffer(9)]],
                      constant AquaSwimmerShadow *swimmers [[buffer(10)]],
                      texture3d<half> cloudField [[texture(10)]],texture2d<half> film [[texture(11)]]) {
    constexpr sampler samp(filter::linear,address::clamp_to_edge);
    float4 scene=world.sample(samp,in.uv);
    float3 c=scene.rgb;
    float3 dir=ray(in.uv,f);
    float z=sceneZ.read(uint2(in.clip.xy));
    if(scene.a<0. && dir.y<-.001) {
        float distance=-f.eyeTime.y/dir.y;
        float2 p=f.eyeTime.xz+distance*dir.xz;
        float3 wake=contactWaves(p,f,steps,wakes,line);
        float4 wind=windSample(p,f,slope,line,packets,false);
        float2 grad=wind.xy+wake.xy;
        float3 normal=normalize(float3(grad.x,1.,grad.y));
        float3 reflected=reflect(dir,normal);
        float2 scale=float2(1./f.rightAspect.w,-1.)*(.5/f.upTan.w);
        float3 virtualRay=reflected*float3(1,-1,1);
        float2 offset=float2(dot(virtualRay,f.rightAspect.xyz),dot(virtualRay,f.upTan.xyz));
        float2 uv=.5+offset*scale/max(.1,dot(virtualRay,f.forward.xyz));
        // Keep the sky halo, but evaluate the solar disc just once,
        // on the short ripples that split its image.
        float3 sky=skyLight(reflected,f,a,b,false);
        // The mirror is half resolution, so a tap spans twice the distance.
        // The reflected street lies beyond the focal plane of the
        // puddle. Soften its virtual image independently of the bottom.
        float reflectionMix=.25*focusMix;
        if(focusDistance>0.)reflectionMix+=depthBlurStrength*.67;
        // Filter coverage and colour together before filling the uncovered
        // fraction with the sky in the direction of this wave.
        float4 detail=reflectionDetail(mirror,uv,reflectionMix);
        float3 env=detail.rgb+(1.-detail.a)*sky;
        float2 bend=float2(dot(grad,f.rightAspect.xz),dot(grad,f.upTan.xz));
        float2 bent=in.uv+bend*scale*scene.a/max(distance,.14)*.57;
        float4 below=world.sample(samp,bent);
        float3 bottom=focusDetail(world,below.a<0.?bent:in.uv,below.a<0.?below:scene,focusMix).rgb;
        bottom*=1.+clamp(wake.z,-.22,.30)*smoothstep(0.,.045,-scene.a);
        float fresnel=pow(1.-saturate(-dot(dir,normal)),4.);
        float coverage=smoothstep(.0,.0015,-scene.a);
        float depth=max(0.,-scene.a-.10);
        float3 attenuated=bottom*exp(-float3(1.42,.53,.30)*depth);
        float3 submerged=mix(attenuated,float3(.49,.625,.65),saturate(-scene.a*.88));
        float height=below.a<0.?below.a:scene.a;
        submerged=suspendedLight(submerged,p,dir,normal,-height,f,mud,mudShape,swimmers,film,sunMap,cloudField SUN_ARG);
        float3 color=mix(submerged,env,.086+.73*fresnel);
        color+=max(env-.94,0.)*(.105+.35*fresnel);
        float activity=saturate(wind.w+12.*length(wake.xy));
        float glitter=sunGlints(p,dir,grad,reflected,activity,1.-detail.a,f,a,b,sunMap SUN_ARG);
        color+=float3(1.,.96,.89)*glitter;
        c=mix(c,color,coverage);
    }else{
        float2 uv=skylineRefraction(in.uv,dir,z,f,sceneZ);
        if(any(uv!=in.uv))c=world.sample(samp,uv,level(0.)).rgb;
        c=focusDetail(world,uv,float4(c,scene.a),focusMix).rgb;
    }
    float mu=dot(dir,f.light.xyz);
    float bloom=0.;
    if(f.focus.z>0. && mu>f.focus.z){
        float2 pos=.5+(dir*sunBasis(f.light.xyz)).xy/(mu*sunWidth);
        bloom=1.6*sunLobe(glow,pos,2)+2.1*sunLobe(glow,pos,4)+1.6*sunLobe(glow,pos,5);
        bloom*=smoothstep(f.focus.z,.989,mu);
        // The narrow core of the lens response also softens silhouettes.
        // Keep it local to the light leaking through real gaps.
        if(bloom>.01){
            float2 pixel=1./float2(world.get_width(),world.get_height());
            float2 radius=pixel*clamp(.00135*world.get_height()/f.upTan.w,1.2,5.);
            float3 soft=0.;
            for(int i=0;i<8;i++){
                float theta=float(i)*2.4;
                float2 delta=radius*sqrt((float(i)+.5)/8.)*float2(cos(theta),sin(theta));
                soft+=min(world.sample(samp,in.uv+delta).rgb,1.);
            }
            c=mix(c,soft*.125,.88*(1.-exp(-2.6*(bloom-.01))));
        }
    }
    if(f.lightRight.y>0. && dir.y>0. && scene.a<skyHeight-1. && bloom<.15){
        c=skySpill(c,in.uv,dir,bloom,f,world,a,b);
    }
    if(mu>.12){
        float light=shaftLight(in.uv,airLength(z,dir,f),air);
        c+=saturate(1.-c)*float3(1.,.955,.815)*(1.-exp(-light));
    }
    if(bloom>0.){
        c+=saturate(1.09-c)*(1.-exp(-bloom*float3(1.08,1.,.86)));
    }
    float2 uv=in.uv-.5;
    c*=1.025-.15*dot(uv,uv);
    c=mix(float3(dot(c,float3(.22,.7,.08))),c,1.09);
    // Ease off positive gain near white. Preserve the brilliant sun core
    // while allowing detail just above display white to reappear in clouds.
    float lift=exposure.y-1.;
    float peak=max(c.r,max(c.g,c.b));
    float protect=lift>0.?smoothstep(.72,1.,peak):smoothstep(1.02,1.20,peak);
    c*=1.+lift*(1.-protect);
    if(focusDistance<=0.)return finishFrame(c,uint2(in.clip.xy),f);
    // Signed circle of confusion in pixels. Reversed Z is already affine
    // in inverse distance, including the refracted image below the surface.
    // Keep a forgiving sharp zone around the whole animal and its shadow.
    float error=1.-focusDistance*(z+depthBias)/depthScale;
    float aperture=min(3.95,.00365*world.get_height()*sqrt(.49/f.upTan.w));
    float radius=depthBlurStrength*aperture*smoothstep(.12,1.,abs(error));
    return float4(c,copysign(radius,error));
}
