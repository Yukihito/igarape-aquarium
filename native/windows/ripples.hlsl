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
#if CAUSTIC_MODE >= 2
// Horizontal travel per metre of depth, in the same normal convention
// as the water pass. Cache only the change from flat to preserve FP16 precision.
float2 sunTravel(float2 slope){
    float3 ray=refract(-normalize(f.light.xyz),normalize(float3(slope.x,1.,slope.y)),.75);
    return ray.xz/max(.1,-ray.y);
}
#endif
[numthreads(8,8,1)]
void waveField(uint2 id:SV_DispatchThreadID){
    uint2 size;
    gridOut.GetDimensions(size.x,size.y);
    float spacing=gridStep(f);
    float2 p=gridCenter(f)+(float2(id)-.5*float(size.x))*spacing;
#if CAUSTIC_MODE < 2
    if(!waveVisible(p,f))return;
#endif
    WindSurface w=windWaves(p,f.eyeTime.w,shoreMap,waveTable,spacing);
    gridOut[id]=float4(w.slope,w.energy);
#if CAUSTIC_MODE >= 2
    // Off-screen entries can illuminate on-screen sand. Populate the full grid.
    float2 slope=0.;
#if CAUSTIC_MODE >= 3
    slope=w.slope;
#endif
#if CAUSTIC_MODE >= 4
    slope+=contactWaves(p,f,shoreMap).xy;
#endif
    float wet=smoothstep(0.,.005,waterline(shoreMap,p).x);
    curvatureOut[id]=float4((sunTravel(slope)-sunTravel(0.))*wet,wet,0.);
#else
    curvatureOut[id]=float4(w.curvature,causticGain(p,f.eyeTime.w,w.energy));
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
#if CAUSTIC_MODE >= 2
// Quadratic B-spline. Equal parallel rays sum to one even between samples.
float2 beamWeight(float2 r){
    float2 a=abs(r);
    float2 t=max(0.,1.5-a),u=max(0.,.5-a);
    return .5*(t*t-3.*u*u);
}
#endif
float focusedLight(float3 p,float pixel){
#if CAUSTIC_MODE == 0
    return caustic(p,f,pixel,curvature,shoreMap,waveTable);
#elif CAUSTIC_MODE == 1
    return 0.;
#else
    if(p.y>=-.004 || pixel>=.009 || f.focus.w<=0.)return 0.;
    float depth=-p.y;
    float2 entry=p.xz-depth*sunTravel(0.);
    float size=windMapWidth(curvature);
    float step=gridStep(f);
    float2 cell=(entry-gridCenter(f))/step+.5*size;
#if CAUSTIC_MODE == 4
    const int radius=3;
#else
    const int radius=6;
#endif
    // Allow for the lateral excursion of the touch wave plus filter support.
    float pitch=max(max(.85*step,pixel),.061*depth/(radius-1.));
    float border=.5*size-max(abs(cell.x-.5*size),abs(cell.y-.5*size))-radius*pitch/step;
    float fade=f.focus.w*smoothstep(2.,14.,border)*smoothstep(.004,.021,depth)
               *(1.-smoothstep(.002,.009,pixel));
    if(fade<=0.)return 0.;
    // Forward project a local bundle onto the horizontal slice at this
    // receiver. Sum all branches, even where rays cross. Dry samples contribute
    // no change from the flat reference. This is not a visibility test.
    float delta=0.;
    [loop] for(int y=-radius;y<=radius;y++){
        [loop] for(int x=-radius;x<=radius;x++){
            float2 i=float2(x,y);
            float3 beam=curvature.SampleLevel(waterSampler,(cell+.5+i*(pitch/step))/size,0).xyz;
            float2 hit=beamWeight(i+beam.xy*(depth/pitch));
            float2 ref=beamWeight(i);
            delta+=beam.z*(hit.x*hit.y-ref.x*ref.y);
        }
    }
    // Preserve the existing diffuse lighting. Bound highlights near folds.
    return fade*clamp(.18*delta,-.067,.21);
#endif
}
