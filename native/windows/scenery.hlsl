// The two sky maps are consecutive samples in time. Only the third map
// is writable during normal playback. See daylight.h for the heap layout.
Texture2D leavesMap : register(t2);
Texture2D silt : register(t3);
Texture2D asphalt : register(t4);
Texture2D poleColor : register(t5);
Texture2D humus : register(t6);
Texture2D barkColor : register(t7);
Texture2D siltDetail : register(t8);
Texture2D asphaltDetail : register(t9);
Texture2D poleDetail : register(t10);
Texture2D soilDetail : register(t11);
Texture2D barkDetail : register(t12);
Texture2D zinc : register(t13);
Texture2D env_plates : register(t14);
Texture2D flats : register(t15);
Texture2D fallen : register(t16);
Texture2D cracks : register(t17);
Texture2D bank : register(t18);
Texture2DArray micro : register(t19);
Texture2D dawn : register(t20);
Texture2D nextSky : register(t21);
Texture2DMS<float4,2> savedRoad : register(t22);
SamplerState groundTile : register(s2);
SamplerState edgeSampler : register(s3);
SamplerState volumeSampler : register(s4);

float2 mapSize(Texture2D tex){
    uint w,h;
    tex.GetDimensions(w,h);
    return float2(w,h);
}
cbuffer Optics : register(b4) {
    float focusMix;
    uint depthOn, adaptOn, detailMask;
};
static const float skyHeight=1100.;
bool hasMicro(Texture2DArray tex){
    uint w,h,layers;
    tex.GetDimensions(w,h,layers);
    return w>1 && (detailMask&4)==0;
}

// @FUNCTIONS
// @RIPPLES
// @BED

// Initialization and staggered sky updates use separate descriptors
// from the graphics passes. Store normalized maps like the Metal originals.
Texture2D src : register(t32);
Texture2D detailSrc : register(t33);
Texture3D field : register(t34);
RWTexture2D<unorm float4> albedoOut : register(u2);
RWTexture2D<unorm float4> detailOut : register(u3);
RWTexture2D<unorm float> boundsOut : register(u4);
RWTexture3D<unorm float2> noiseOut : register(u5);
RWTexture2D<unorm float4> domeOut : register(u6);
cbuffer Bake : register(b1) { float4 lightTime; uint firstRow; uint bark; };

[numthreads(8,8,1)]
void bakeRelief(uint2 id:SV_DispatchThreadID){
    uint2 size;
    albedoOut.GetDimensions(size.x,size.y);
    if(any(id>=size))return;
    // @RELIEF
    albedoOut[id]=float4(base,.5+relief*2.);
    detailOut[id]=float4(.5+slope*.5,rough,1.-.48*pore);
}
[numthreads(8,8,1)]
void downsample(uint2 id:SV_DispatchThreadID){
    uint2 size;
    albedoOut.GetDimensions(size.x,size.y);
    if(any(id>=size))return;
    float2 p=(float2(id)+.5)/float2(size);
    albedoOut[id]=src.SampleLevel(edgeSampler,p,0);
    detailOut[id]=detailSrc.SampleLevel(edgeSampler,p,0);
}
[numthreads(8,8,1)]
void bakeCracks(uint2 id:SV_DispatchThreadID){
    uint2 size;
    boundsOut.GetDimensions(size.x,size.y);
    if(any(id>=size))return;
    // @CRACK
    boundsOut[id]=saturate(d/crackRange);
}
[numthreads(8,4,4)]
void makeCloudNoise(uint3 id:SV_DispatchThreadID){
    uint w,h,d;
    noiseOut.GetDimensions(w,h,d);
    float3 p=(float3(id)+.5)/float(w);
    // @CLOUD
    noiseOut[id]=float2(lerp(broad,cell,.34),cell);
}
[numthreads(8,8,1)]
void makeDome(uint2 id:SV_DispatchThreadID){
    id.y+=firstRow;
    uint w,h;
    domeOut.GetDimensions(w,h);
    float2 uv=(float2(id)+.5)*(2./float(w))-1.;
    // @DOME
    domeOut[id]=radiance;
}

float4 daylight(Screen s):SV_Target {
    return float4(skyLight(ray(s.uv,f),f,dawn,nextSky),skyHeight);
}
Surface street(AquaVertex a){
    Surface v=(Surface)0;
    v.world=a.position;
    v.normal=a.normal;
    v.kind=a.material;
    v.tint=a.tint;
    v.uv=a.uv;
    v.local=a.position;
    float k=v.kind;
    if(k==ShoreCurb || k==ShoreBuilding || k==ShoreWindow || k==ShoreRailing)v.local.xy=a.jawGill;
    if(k==ShoreBark){
        v.trunkAxis.xy=a.jawGill;
        v.local=float3(a.uv,a.motion);
    }
    if(k==ShoreEnamel || k==ShorePavement)v.local.x=a.motion;
    if(k==ShorePavement)v.local.yz=a.jawGill;
    if(k==ShoreSoil || k==ShorePole || k==ShoreSteel || k==ShoreManhole)v.local.y=a.motion;
    v=sway(v,a);
    v.clip=submergedClip(v.world,f);
    return v;
}
Surface reflectedStreet(AquaVertex a,out float cut:SV_ClipDistance){
    Surface v=street(a);
    cut=v.world.y;
    v.clip=project(v.world*float3(1,-1,1),f);
    return v;
}
Surface sun(AquaVertex a){
    Surface v=street(a);
    float3 q=shadowPosition(v.world,f);
    if(v.kind==ShoreLitter)q.z-=.091*.0016;
    v.clip=float4(q,1.);
    return v;
}
void cutout(Surface v){
    clip(leavesMap.Sample(edgeSampler,v.uv).a-.51);
}
float4 leafWorld(Surface v,out uint mask:SV_Coverage):SV_Target {
    float4 leaf=leavesMap.Sample(edgeSampler,v.uv);
    clip(leaf.a-.32);
    mask=leaf.a<.67?1u:3u;
    return float4(foliage(v,leaf,f,shadow),v.world.y);
}

float4 leafMirror(Surface v):SV_Target {
    float4 leaf=leavesMap.Sample(edgeSampler,v.uv);
    clip(leaf.a-.49);
    return float4(foliage(v,leaf,f,shadow),1.);
}
float4 streetColor(Surface v,bool reflection){
    float3 p=v.world;
    float alpha=reflection?1.:p.y;
    float3 n=normalize(v.normal);
    float3 view=normalize(f.eyeTime.xyz-p),light=f.light.xyz;
    // @OBJECTS
    float3 bounce=0.;
#ifdef BANK_LIGHT
    // @BOUNCE
#endif
    if(!reflection){
        c+=focusedLight(p,pixel);
        if(p.y<0. && (v.kind==ShoreLitter || v.kind==ShoreStone || v.kind==ShoreGrit))
            c*=swimmerLighting(p,f,membraneMap,true,shadeAmount);
    }
    c*=lerp(1.,float3(.51,.575,.665),shadeAmount*(v.kind==ShoreButterbur?.43:.65));
    return float4(lerp(c+bounce,float3(.81,.88,.955),morningHaze(p,f)),alpha);
}

float4 surface(Surface v):SV_Target {return streetColor(v,false);}
float4 surfaceMirror(Surface v):SV_Target {return streetColor(v,true);}

// Never cache moving shadows, or the water and animals above the road.
float3 baseRoad(Surface v){
    float3 view=normalize(f.eyeTime.xyz-v.world);
    float pixel=max(.00006,length(fwidth(v.world.xz))*.64);
    return roadMaterial(v,normalize(v.normal),view,f.light.xyz,pixel,cracks,
                        asphalt,asphaltDetail,silt,siltDetail,humus,soilDetail,micro);
}
float4 lightRoad(float3 c,Surface v){
    float pixel=max(.00006,length(fwidth(v.world.xz))*.64);
    c=trackedSand(c,v,pixel,f.light.xyz,printMap);
    float amount=shade(v.world,normalize(v.normal),false,shadow,f);
    float3 bounce=0.;
#ifdef BANK_LIGHT
    bounce=c*groundGain(v.world.xz,bank)*lerp(.34,.48,amount);
#endif
    c+=focusedLight(v.world,pixel);
    if(v.world.y<0.)c*=swimmerLighting(v.world,f,membraneMap,true,amount);
    c*=lerp(1.,float3(.51,.575,.665),amount*.72);
    return float4(lerp(c+bounce,float3(.81,.88,.955),morningHaze(v.world,f)),v.world.y);
}
float4 liveRoad(Surface v):SV_Target {
    return lightRoad(f16tof32(f32tof16(baseRoad(v))),v);
}
float4 bakeRoad(Surface v,uint face:SV_PrimitiveID):SV_Target {
    return float4(baseRoad(v),float(face&2047u));
}
float4 litRoad(Surface v,uint mask:SV_Coverage,uint face:SV_PrimitiveID):SV_Target {
    uint2 pixel=uint2(v.clip.xy);
    float4 cached=savedRoad.Load(pixel,firstbitlow(max(1u,mask)));
    if((mask&3u)==3u && cached.a!=float(face&2047u))cached=savedRoad.Load(pixel,1);
    return lightRoad(cached.rgb,v);
}
