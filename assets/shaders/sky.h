// The street is only 21 m long. Cache sky radiance in world directions
// instead of repeating the volume integration for every view and reflection.
// Distances here are in km. The lower cloud deck starts at 1100 m.
// Scale drift in both layers without speeding up the billows in cloudMass.
AQUA_CONST float driftScale=1.25;
AQUA_CONST float2 breeze=driftScale*float2(.0038,-.0012);

#ifdef __METAL_VERSION__
constexpr sampler volumeSampler(coord::normalized,address::repeat,filter::linear);
float2 cloudTap(AQUA_VOLUME volume,float3 uv){
    return float2(volume.sample(volumeSampler,uv).rg);
}
#else
float2 cloudTap(Texture3D volume,float3 uv){
    return volume.SampleLevel(volumeSampler,uv,0).rg;
}
#endif

float3 lattice(int3 cell,int n){
    uint3 p=uint3(cell)&uint(n-1);
    uint h=p.x*1597334677u+p.y*3812015801u+p.z*2798796415u;
    h=(h^(h>>16))*0x7feb352du;
    h=(h^(h>>15))*0x846ca68bu;
    h^=h>>16;
    return float3(h&1023u,(h>>10)&1023u,h>>20)*float3(1./1024.,1./1024.,1./4096.);
}
float smoothVolume(float3 uv,int n){
    float3 p=uv*float(n);
    int3 c=int3(floor(p));
    float3 f=smoothstep(0.,1.,fract(p));
    float sum=0.;
    for(int z=0;z<2;z++)for(int y=0;y<2;y++)for(int x=0;x<2;x++){
        float3 w=mix(1.-f,f,float3(x,y,z));
        sum+=w.x*w.y*w.z*lattice(c+int3(x,y,z),n).x;
    }
    return sum;
}
float billows(float3 uv,int n){
    float3 p=uv*float(n);
    int3 c=int3(floor(p));
    float nearest=1.;
    for(int z=-1;z<=1;z++)for(int y=-1;y<=1;y++)for(int x=-1;x<=1;x++){
        int3 off=int3(x,y,z);
        float3 v=float3(off)+.1+.8*lattice(c+off,n)-fract(p);
        nearest=min(nearest,dot(v,v));
    }
    return 1.-sqrt(nearest);
}
// Tileable base shape and finer cellular erosion, generated once on the GPU.
float2 cloudNoise(float3 p){
    float broad=.54*smoothVolume(p,4)+.27*smoothVolume(p,8)
               +.13*smoothVolume(p,16)+.06*smoothVolume(p,32);
    float cell=.57*billows(p,8)+.29*billows(p,16)+.14*billows(p,32);
    return float2(mix(broad,cell,.34),cell);
}

float cloudMass(float3 p,AQUA_VOLUME field,bool detail,float time){
    float h=(p.y-1.10)/.43;
    if(h<0. || h>1.)return 0.;
    float3 q=p*float3(.238,.305,.238)+float3(.51,.26,.12);
    q.x-=.026*h*h;
    float shape=float(cloudTap(field,q).r);
    // A fairly level condensation base, then increasingly sparse turrets.
    float body=shape-.546-.19*h*h-.15*(1.-smoothstep(0.,.14,h));
    if(body<-.09)return 0.;
    float mid=float(cloudTap(field,q*4.31+float3(-.0006,-.00035,.00032)*time).g)-.5;
    body+=.22*mid;
    if(detail && body>-.05 && body<.12){
        float fine=float(cloudTap(field,q*15.71+float3(-.0024,-.0021,.0013)*time).g)-.5;
        float micro=float(cloudTap(field,q*41.5).g)-.5;
        body+=(.095*fine+.041*micro)*smoothstep(-.05,-.02,body);
    }
    return saturate(body*13.)*smoothstep(0.,.055,h)*(1.-smoothstep(.8,1.,h));
}

float3 clearMorning(float3 d,float mu,float time){
    float y=saturate(d.y);
    float3 sky=mix(float3(.96,.965,.973),float3(.14,.46,.798),1.-exp(-2.93*y));
    sky+=float3(.22,.163,.10)*pow(saturate(mu),4.);
    // Thin wind-combed strands above the cumulus.
    float2 p=d.xz/(y+.065)-time*driftScale*float2(.0014,.0003);
    p=float2(.88*p.x+.47*p.y,.88*p.y-.47*p.x);
    float band=fbm(p*1.15+3.);
    p.y+=.23*noise(p*2.)+.023*noise(p*10.)+.007*noise(p*32.);
    float threads=fbm(p*float2(4.5,33.));
    float veil=smoothstep(.51,.78,band)*smoothstep(.26,.82,threads);
    return mix(sky,float3(1.,1.,1.01),veil*.155*smoothstep(0.,.34,y));
}
float4 cloudLight(float3 d,float3 sun,float time,AQUA_VOLUME field){
    float mu=dot(d,sun);
    float3 clear=clearMorning(d,mu,time);
    if(d.y<.06)return float4(clear,1.);
    float haze=smoothstep(.06,.25,d.y)*exp(-.083/d.y);
    float3 origin=float3(-breeze.x*time,0.,-breeze.y*time);
    float trans=1.;
    float3 glow=0.;
    float phase=pow(saturate(mu),8.);
    // Integrate front-to-back and stop behind dense regions. Extra samples
    // along shallow rays keep the flat base from breaking into layers.
    float count=mix(93.,43.,smoothstep(.08,.89,d.y));
    float ds=.43/(count*d.y);
    for(int i=0;i<count;i++){
        float3 p=origin+d*(1.10/d.y+(float(i)+.5)*ds);
        float density=cloudMass(p,field,true,time);
        if(density<.001)continue;
        float optical=0.;
        float offset=.0, span=.024;
        for(int j=0;j<6;j++){
            float3 q=p+sun*(offset+.5*span);
            if(q.y>1.53)break;
            optical+=span*cloudMass(q,field,false,time);
            offset+=span;
            span*=1.55;
        }
        float direct=exp(-optical*21.);
        float diffuse=exp(-optical*4.8);
        float height=saturate((p.y-1.10)/.43);
        float3 source=float3(.55,.612,.699)+float3(.115,.115,.095)*height
            +float3(.225,.205,.176)*diffuse
            +float3(1.,.962,.86)*direct*(.263+.29*phase);
        float alpha=1.-exp(-density*ds*36.);
        glow+=trans*alpha*source;
        trans*=1.-alpha;
        if(trans<.008)break;
    }
    float3 cloud=mix(float3(.91,.936,.978)*(1.-trans),glow,haze);
    return float4(clear*trans+cloud,trans);
}
// Equal-area disk. No longitude seam, including in the reflected hemisphere.
float4 domeRadiance(uint2 id,float2 uv,float r2,float4 lightTime,AQUA_VOLUME field){
    float3 d=float3(uv.x,0.,uv.y)*sqrt(2.-r2);
    d.y=1.-r2;
    float4 radiance=cloudLight(d,lightTime.xyz,lightTime.w,field);
    // Dither before quantizing the smooth blue gradient. Store the
    // transmittance separately so sunlight can recede behind a thick cloud.
    radiance.rgb=radiance.rgb*.72+(random3(float2(id)).x-.5)/255.;
    return radiance;
}

float4 domeSample(AQUA_HALF_IMAGE dome,float3 d,float2 shift){
    d.xz+=shift*d.y;
    d=normalize(d);
    float2 uv=.5+.5*d.xz*rsqrt(1.+d.y);
#ifdef __METAL_VERSION__
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear);
    return float4(dome.sample(s,uv));
#else
    return dome.Sample(edgeSampler,uv);
#endif
}
float4 daylightDome(float3 d,AQUA_FRAME f,AQUA_HALF_IMAGE a,AQUA_HALF_IMAGE b){
    // Advect both samples to the current time at mid-cloud height to
    // prevent dissolving edges as we interpolate between two completed maps.
    float t=f.focus.x;
    float2 flow=breeze*(f.focus.y/1.24);
    return mix(domeSample(a,d,-flow*t),domeSample(b,d,flow*(1.-t)),t);
}
float3 skyLight(float3 d,AQUA_FRAME f,AQUA_HALF_IMAGE a,AQUA_HALF_IMAGE b,bool disc=true){
    d.y=max(.001,d.y);
    float4 c=daylightDome(d,f,a,b);
    float delta=max(0.,1.-dot(d,f.light.xyz));
    float glare=.018/(.018+delta*14.);
    if(disc)glare+=2.3*exp(-delta*42000.);
    return c.rgb/.72+float3(1.1,.81,.49)*glare*c.a;
}
