// The world retains signed physical height. Only the developed image
// repurposes alpha as the signed radius of the circle of confusion.

// @AIR_LENGTH
float2 shafts(Screen v):SV_Target {
    // @SHAFTS
}
// @SCATTER
float4 extractSun(Screen v):SV_Target {
    float2 xy=(v.uv-.5)*sunWidth;
    // @EXTRACT
    return source.xxxx;
}
// @OPTICAL

// A single group owns both histories. Read the last accepted pair and
// write the other one. The camera can still refocus while time is frozen.
groupshared float4 sums[256];
[numthreads(256,1,1)]
void adaptEye(uint id:SV_GroupIndex) {
    float4 history=fresh?float4(-1,1,0,1):historyBuffer[readPair];
    float focusDistance=fresh?0.:historyBuffer[readPair+1].x;
    // @METER
    if(id==0) {
        historyBuffer[2-readPair]=history;
        historyBuffer[3-readPair]=float4(focusDistance,0,0,0);
    }
}
// @FOCUS
#ifndef SSAA_HEIGHT
#define SSAA_HEIGHT 0
#endif
float2 filmSize(Texture2D image);
float4 unblurred(float3 c,uint2 pixel);
// @SUSPENSION
#if SCATTER_MODE && SCATTER_MODE != 6
// An additional fine suspended fraction. Keep the visible grains and eddies
// untouched in every mode. The packed event list is zero-filled by Bed.
float fines(float3 p){
    float density=0.;
    [loop] for(uint i=0;i<AquaSiltCapacity;i++){
        AquaPlume kick=plumes[i];
        if(kick.origin.z<=0.)break;
        float age=kick.origin.w;
        float2 d=(p.xz-kick.origin.xy)/kick.origin.z;
        if(dot(d,d)>.25 || age>=3.)continue;
        // Four banks of lobes, in the emission frame rather than today's pose.
        float2 axis=kick.axis.xy;
        float reach=1.-exp(-2.95*age);
        float4 load=min(1.4,kick.load);
        float4 spread=reach*(.043+.044*load+.029*kick.axis.w);
        float4 dx=dot(d,axis)-float4(.052,.052,-.059,-.059)+.56*spread;
        float4 dz=dot(d,float2(-axis.y,axis.x))*float4(-1,1,-1,1)
                  -float4(.064,.064,.055,.055)-spread;
        float4 lift=(.016+.033*load+.020*kick.axis.w)*(1.-exp(-4.8*age))*(1.-age*age/9.);
        float4 dy=(p.y-kick.floor)/kick.origin.z-.002-.67*lift;
        float radius=.038+.032*reach+.014*age;
        float4 h=.014+.36*lift+.009*reach;
        float4 r2=(dx*dx+dz*dz)/(radius*radius)+dy*dy/(h*h);
        float fade=smoothstep(0.,.19,age)*(1.-smoothstep(.45,3.,age))/(1.+1.3*age);
        density+=fade*dot(load,exp2(-1.42*r2));
    }
    if(density<=.0001)return 0.;
    float2 swirl=cloudField.SampleLevel(volumeSampler,p*8.+float3(0,-.18*f.eyeTime.w,0),0).rg;
    return min(2.,density)*clamp(.1+dot(swirl,float2(.8,1.)),.5,1.6);
}

float columnSun(float3 p){
    float3 q=shadowPosition(p,f);
    float visibility=shadow.SampleCmpLevelZero(pcf,q.xy*float2(.5,-.5)+.5,q.z-.00022);
    float shadeAmount=1.-visibility;
    float blend=sunBlend(max(abs(q.x),abs(q.y)));
    if(blend>0.)shadeAmount=lerp(shadeAmount,streetShade(p,f,wideSun,0.),blend);
    swimmerLighting(p,f,membraneMap,false,shadeAmount);
    return 1.-shadeAmount;
}

// Integrate the camera segment front to back, with exact transmittance
// within each piecewise constant cell. Distances are metres. Coefficients
// are study parameters in the renderer's colour space, not measured water.
float3 waterColumn(float3 bottom,float2 surface,float3 view,float3 normal,float depth){
    float3 dir=refract(view,normal,.75);
    float lengthInWater=depth/max(.25,-dir.y);
    const float3 extinction=float3(1.49,1.04,.86);
#if SCATTER_MODE == 1
    return bottom*exp(-extinction*lengthInWater);
#else
    const int count=SCATTER_MODE==4?4:16;
    float ds=lengthInWater/count;
    float3 sunlight=refract(-normalize(f.light.xyz),float3(0,1,0),.75);
    float mu=dot(-dir,sunlight);
    const float g=.26;
    float phase=(1.-g*g)*pow(1.+g*g-2.*g*mu,-1.5);
    float3 through=1.,lightSum=0.;
    [loop] for(int j=0;j<count;j++){
        float3 p=float3(surface.x,0.,surface.y)+dir*((j+.5)*ds);
        float solar=1.,dust=0.;
#if SCATTER_MODE >= 3
        solar=columnSun(p);
#endif
#if SCATTER_MODE >= 4
        dust=6.5*fines(p);
#endif
        float3 direct=solar*phase*float3(.98,.94,.84)*exp(-extinction*(p.y/sunlight.y));
        float3 source=float3(.63,.74,.78)*(float3(.24,.32,.36)+direct)
                     +dust*float3(.88,.72,.48)*(.42+direct);
        float3 sigma=extinction+dust;
        float3 transmittance=exp(-sigma*ds);
        lightSum+=through*source*((1.-transmittance)/sigma);
        through*=transmittance;
    }
    return through*bottom+lightSum;
#endif
}
#endif

float4 water(Screen v):SV_Target {
    float4 scene=sceneColor.Load(int3(v.clip.xy,0));
    float3 c=scene.rgb;
    float3 dir=ray(v.uv,f);
    float z=sceneZ.Load(int3(v.clip.xy,0));
    float focusDistance=depthOn?eye[1].x:0.;
    float4 exposure=adaptOn?eye[0]:float4(0,1,0,1);
    // @OPTICS
    // @COMPOSITE
}
// Integrate the footprint of one 4K pixel before grain. At 1.5x the
// overlap along each axis alternates 2:1 then 1:2. At 2x it is 1:1.
float4 filmPixel(uint2 p) {
#if SSAA_HEIGHT == 3240
    int2 q=(p*3u)/2u;
    float2 t=(1.+float2(p&1u))/3.;
#elif SSAA_HEIGHT == 4320
    int2 q=p*2u;
    float2 t=float2(.5,.5);
#else
    return lensImage.Load(int3(p,0));
#endif
#if SSAA_HEIGHT
    float4 a=lerp(lensImage.Load(int3(q,0)),lensImage.Load(int3(q+int2(1,0),0)),t.x);
    float4 b=lerp(lensImage.Load(int3(q+int2(0,1),0)),lensImage.Load(int3(q+1,0)),t.x);
    return lerp(a,b,t.y);
#endif
}
float2 filmSize(Texture2D image){
#if SSAA_HEIGHT
    return float2(3840,2160);
#else
    return mapSize(image);
#endif
}
float4 unblurred(float3 c,uint2 pixel){
#if SSAA_HEIGHT
    return float4(c,0.);
#else
    return finishFrame(c,pixel,f);
#endif
}
float4 develop(Screen v):SV_Target {
    // @DEVELOP
}
