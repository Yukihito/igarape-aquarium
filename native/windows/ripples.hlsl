// @GLINT

[numthreads(AquaGustSlots*AquaPacketsPerGust,1,1)]
void prepareWind(uint lane:SV_DispatchThreadID){
    packetOut[lane]=windPacket(lane,f.eyeTime.w);
}

// Each dispatch binds its own output at u0. The two grids are independent.
[numthreads(8,8,1)]
void plantWind(uint2 id:SV_DispatchThreadID){
    uint2 size;
    gridOut.GetDimensions(size.x,size.y);
    float2 uv=(float2(id)+.5)/float2(size)-.5;
    gridOut[id]=plantResponse(uv,f.eyeTime.w);
}
[numthreads(8,8,1)]
void waveField(uint2 id:SV_DispatchThreadID){
    uint2 size;
    gridOut.GetDimensions(size.x,size.y);
    float spacing=gridStep(f);
    float2 p=gridCenter(f)+(float2(id)-.5*float(size.x))*spacing;
#if CAUSTIC_MODE == 6 || CAUSTIC_MODE == 1
    if(!waveVisible(p,f))return;
#endif
    WindSurface w=windWaves(p,f.eyeTime.w,shoreMap,waveTable,spacing);
    gridOut[id]=float4(w.slope,w.elevation,w.energy.y);
#if CAUSTIC_MODE == 6 || CAUSTIC_MODE == 1
    curvatureOut[id]=float4(w.curvature,causticGain(p,f.eyeTime.w,w.energy));
#else
    float2 slope=w.slope;
#if CAUSTIC_MODE == 2
    slope=0.;
#elif CAUSTIC_MODE != 3
    slope+=contactWaves(p,f,shoreMap).xy;
#endif
    curvatureOut[id]=lightBeam(slope,waterline(shoreMap,p).x,f);
#endif
}
[numthreads(8,8,1)]
void mirrorMip(uint2 id:SV_DispatchThreadID){
    uint2 size;
    gridOut.GetDimensions(size.x,size.y);
    if(any(id>=size))return;
    gridOut[id]=mirrorSource.SampleLevel(waterSampler,(float2(id)+.5)/float2(size),0);
}

Surface sway(Surface v,AquaVertex a){
    if(!shoreWind(v.kind))return v;
    float4 bend=branches.SampleLevel(waterSampler,.5+a.jawGill/windSpan,0);
    return bendPlant(v,a,bend,f.eyeTime.w);
}
float focusedLight(float3 p,float pixel){
#if CAUSTIC_MODE == 6
    return caustic(p,f,pixel,curvature,shoreMap,waveTable);
#elif CAUSTIC_MODE == 1
    return 0.;
#else
    return refractedLight(p,f,pixel,curvature);
#endif
}

// First-order intersection: sample at the mean plane, then advance
// along the eye ray. Fade near grazing angles where this is ill-conditioned.
float bankElevation(float2 p,float3 view,float4 wake,float4 wind){
    if(!(detailMask & 32u))return 0.;
    float edge=1.-smoothstep(.04,.15,waterline(shoreMap,p).x);
    return edge*smoothstep(.04,.16,-view.y)*clamp(wake.w+wind.z,-.003,.003);
}

// zw of the Windows shoreline hold signed distance to the concrete
// section (0.2 mm units) and the steepness of that face. Bilinear
// interpolation locates a straight edge between centimetre grid points.
float2 curbSection(float2 p){
    float2 uv=.5+p*100./mapSize(shoreMap);
    float2 zw=shoreMap.SampleLevel(waterSampler,uv,0).zw;
    return float2((zw.x*255.-128.)*.0002,zw.y);
}

// Linearised Young-Laplace profile, measured from the passing wave.
// xy = additional negative gradient, z = rise along world up in metres.
// Use this same intersection for raster coverage and both optical rays.
float3 curbMeniscus(float2 p,float3 view,float wave){
    if(!(detailMask & 64u) || view.y>=-.04)return 0.;
    float2 along=view.xz/view.y;
    float2 q=p+along*wave;
    float2 wall=curbSection(q);
    if(wall.y<=0. || abs(wall.x)>.022)return 0.;
    float2 dx=float2(.005,0.);
    float2 g=float2(curbSection(q+dx).x-curbSection(q-dx).x,
                    curbSection(q+dx.yx).x-curbSection(q-dx.yx).x)*100.;
    float strength=length(g);
    float2 outward=g/max(strength,.001);
    float fade=smoothstep(.04,.16,-view.y)*smoothstep(.18,.85,strength);
    fade*=1.-smoothstep(2.5,5.,length(float3(q.x,wave,q.y)-f.eyeTime.xyz));
    const float capillary=.0027;
    // Slightly uneven wetting anchored to the concrete, not the camera.
    float2 foot=q-wall.x*outward;
    float contact=(.00125+.00045*noise(foot*85.))*wall.y*fade;
    // At shallow angles the height also moves the ray away from the
    // wall. Solve h = h0 exp(-(d + h*s)/L) along that ray. Don't extend
    // a second sheet behind a back-facing wall.
    float s=max(0.,dot(outward,along));
    float h=contact*exp(-max(wall.x,0.)/capillary);
    [unroll] for(int i=0;i<3;i++){
        float target=contact*exp(-max(wall.x+s*h,0.)/capillary);
        h+=(target-h)/(1.+s*target/capillary);
    }
    h*=1.-smoothstep(.012,.020,abs(wall.x));
    return float3(outward*(h/capillary),h);
}

// p is the eye ray's intersection with the mean plane, in metres.
// Keep this parameterisation for the wind, wake and shoreline grids.
float2 meanWaterPoint(float3 view) {
    return f.eyeTime.xz - view.xz * (f.eyeTime.y / view.y);
}

// Coverage needs only rise. The final water pass also uses the separate
// waves for planar reflection, caustics and glitter. All callers inline
// this calculation so unused fields need no texture or intermediate pass.
struct BankSurface {
    float4 wake, wind;
    float rise, capillaryHeight;
    float2 slope;
    float3 normal;
};

BankSurface sampleBankSurface(float2 p, float3 view) {
    BankSurface s;
    s.wake = contactSurface(p,f,shoreMap);
    s.wind = windSample(p,f,slopes,shoreMap,waveTable,false);
    float2 slope = s.wake.xy + s.wind.xy;
    float wave = bankElevation(p,view,s.wake,s.wind);
    float3 meniscus = curbMeniscus(p,view,wave);
    s.rise = wave + meniscus.z;
    s.capillaryHeight = meniscus.z;
    s.slope = slope + meniscus.xy;
    s.normal = normalize(float3(s.slope.x,1.,s.slope.y));
    return s;
}

// Move along the eye ray, not straight up. Both optical rays start here.
float3 waterRayOrigin(float2 p, float3 view, float rise) {
    return float3(p.x,0.,p.y) + view*(rise/view.y);
}
