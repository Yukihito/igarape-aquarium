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
    noiseOut[id]=cloudNoise(p);
}
[numthreads(8,8,1)]
void makeDome(uint2 id:SV_DispatchThreadID){
    id.y+=firstRow;
    uint w,h;
    domeOut.GetDimensions(w,h);
    float2 uv=(float2(id)+.5)*(2./float(w))-1.;
    float r2=dot(uv,uv);
    if(r2>1.01)return;
    domeOut[id]=domeRadiance(id,uv,r2,lightTime,field);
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
    if(k==ShoreBuilding || k==ShoreWindow || k==ShoreRailing)v.local.z=a.motion;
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
Surface wideSunVertex(AquaVertex a){
    Surface v=street(a);
    v.clip=float4(widePosition(v.world,f),1.);
    return v;
}
void cutout(Surface v){
    clip(leavesMap.Sample(edgeSampler,v.uv).a-.51);
}
float4 leafWorld(Surface v,out uint mask:SV_Coverage):SV_Target {
    float4 leaf=leavesMap.Sample(edgeSampler,v.uv);
    // The existing .32/.67 thresholds quantize a .145 to .845 alpha ramp.
#if SCENE_SAMPLES == 2
    clip(leaf.a-.32);
    mask=leaf.a<.67?1u:3u;
#else
    uint count=uint(saturate((leaf.a-.145)/.7)*SCENE_SAMPLES+.5);
    clip(float(count)-.5);
    mask=(1u<<count)-1u;
#endif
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
        bool bed=p.y<0. && (v.kind==ShoreLitter || v.kind==ShoreStone || v.kind==ShoreGrit);
        if(bed)bounce-=crawlerLoss(p,n,c,bounce);
        c+=focusedLight(p,pixel);
        if(bed)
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
// The sun map is sheared onto the horizontal road. Project the angular
// radius of the solar disc along that shear: the footprint on the road is
// an ellipse. Filter three overlapping height bands independently so a
// foreground leg never inherits the filter width of a neighbouring tree.
float discTap(float2 uv, float texels, float depth, int band) {
    // Classify before interpolating. Bilinear filtering raw depth first
    // would invent an intermediate blocker along every silhouette.
    float4 gap = (depth - shadow.GatherRed(edgeSampler,uv)) / .091;
    float4 mid = smoothstep(.12,.65,gap);
    float4 farMask = smoothstep(.85,2.6,gap);
    float4 weight = band == 0 ? (1.-mid)*step(.0012,gap) :
                    band == 1 ? mid-farMask : farMask;
    float2 t = frac(uv*texels-.5);
    // Gather order is lower left, lower right, upper right, upper left.
    return lerp(lerp(weight.w,weight.z,t.x),lerp(weight.x,weight.y,t.x),t.y);
}

float2 discOffset(int i, int count, float2 axis, float stretch) {
    // Fixed equal-area spiral. No dependence on screen pixels or time.
    float theta = 2.39996323 * float(i);
    float radius = sqrt((float(i)+.5)/float(count));
    return radius*(cos(theta)*stretch*axis + sin(theta)*float2(-axis.y,axis.x));
}

float roadShade(float3 p, float3 n) {
    if (!(detailMask & 128u)) return shade(p,n,false,shadow,f);
    float3 q = shadowPosition(p,f);
    float edge = max(abs(q.x),abs(q.y));
    float blend=sunBlend(edge);
    float broad=0.;
    if(blend>0.)broad=streetShade(p,f,wideSun,0.);
    if(blend>=1.)return broad;
    uint width,height;
    shadow.GetDimensions(width,height);
    float2 uv = q.xy*float2(.5,-.5)+.5;
    float2 axis = normalize(f.light.xz*float2(1,-1));
    float stretch = 1./f.light.y;
    // tan(0.53 degrees / 2), per metre of vertical separation.
    float scale = .004625*stretch/(2.*f.lightRight.w);
    float contact = 0., middle = 0., canopy = 0.;
    // A foot or antenna is only millimetres above its shadow. Keep the
    // four bilinear footprints contiguous even at maximum magnification.
    float closest = .36/float(width);
    [unroll] for (int i=0;i<4;i++) {
        float2 off = float2((i&1)-.5,(i>>1)-.5)*closest*2.;
        contact += discTap(uv+off,width,q.z,0);
    }
    [unroll] for (int j=0;j<8;j++)
        middle += discTap(uv+.60*scale*discOffset(j,8,axis,stretch),width,q.z,1);
    [unroll] for (int k=0;k<24;k++)
        canopy += discTap(uv+3.2*scale*discOffset(k,24,axis,stretch),width,q.z,2);
    return lerp(saturate(contact*.25 + middle*.125 + canopy/24.),broad,blend);
}

float4 lightRoad(float3 c,Surface v){
    float pixel=max(.00006,length(fwidth(v.world.xz))*.64);
    c=trackedSand(c,v,pixel,f.light.xyz,printMap);
    float3 n=normalize(v.normal);
    float amount=roadShade(v.world,n)+distantPower(v.world,f,pixel,powerShadow);
    float3 bounce=0.;
#ifdef BANK_LIGHT
    bounce=c*groundGain(v.world.xz,bank)*lerp(.34,.48,amount);
#endif
    if(v.world.y<0.)bounce-=crawlerLoss(v.world,n,c,bounce);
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
    // The bake can contain several faces at a shared edge. Search only covered samples.
    uint bits=max(1u,mask&((1u<<SCENE_SAMPLES)-1u));
    float4 cached=savedRoad.Load(pixel,firstbitlow(bits));
#if SCENE_SAMPLES == 2
    if(bits==3u && cached.a!=float(face&2047u))cached=savedRoad.Load(pixel,1);
#else
    bits&=bits-1u;
    [loop] while(bits!=0 && cached.a!=float(face&2047u)){
        cached=savedRoad.Load(pixel,firstbitlow(bits));
        bits&=bits-1u;
    }
#endif
    return lightRoad(cached.rgb,v);
}
