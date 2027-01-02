// Zero is the shipped material. Keep the original experiment's modes
// (off, flat, wind, 7x7, 13x13) and its former control (6) replayable.
#ifndef CAUSTIC_MODE
#define CAUSTIC_MODE 0
#endif

// Horizontal travel per metre of depth, in the same normal convention
// as the water pass. Cache only the change from flat to preserve FP16 precision.
float2 sunTravel(float2 slope,AQUA_FRAME f){
    float3 ray=refract(-normalize(f.light.xyz),normalize(float3(slope.x,1.,slope.y)),.75);
    return ray.xz/max(.1,-ray.y);
}

float4 lightBeam(float2 slope,float shoreDistance,AQUA_FRAME f){
    float wet=smoothstep(0.,.005,shoreDistance);
    return float4((sunTravel(slope,f)-sunTravel(float2(0.,0.),f))*wet,wet,0.);
}

// Quadratic B-spline. Equal parallel rays sum to one even between samples.
float2 beamWeight(float2 r){
    float2 a=abs(r);
    float2 t=max(0.,1.5-a),u=max(0.,.5-a);
    return .5*(t*t-3.*u*u);
}

#ifdef __METAL_VERSION__
template<int extent>
float sumBeams(AQUA_HALF_IMAGE field,float2 origin,float pitch,float step,float depth){
    float delta=0.;
    // Trace the bundle to this receiver's horizontal slice. Subtract the
    // flat reference per ray so dry samples and flat water contribute zero.
    #pragma unroll
    for(int y=-extent;y<=extent;y++){
        #pragma unroll
        for(int x=-extent;x<=extent;x++){
            float2 i=float2(x,y);
            float3 beam=pixelTap(field,origin+i*(pitch/step)).xyz;
            float2 hit=beamWeight(i+beam.xy*(depth/pitch));
            float2 base=beamWeight(i);
            delta+=beam.z*(hit.x*hit.y-base.x*base.y);
        }
    }
    return delta;
}

// Include the bilinear footprint of the entire 7x7 bundle. Filtering
// cannot exceed the largest absolute component in the contributing tiles.
float beamBound(AQUA_HALF_IMAGE field,float2 origin,float span){
    uint2 lo=uint2(floor(origin-.5-span))/uint(AquaBeamTile);
    uint2 hi=uint2(ceil(origin-.5+span))/uint(AquaBeamTile);
    half peak=0.;
    for(uint y=lo.y;y<=hi.y;y++){
        for(uint x=lo.x;x<=hi.x;x++){
            peak=max(peak,field.read(uint2(x,y)*uint(AquaBeamTile)).w);
        }
    }
    return float(peak);
}
#endif

float refractedLight(float3 p,AQUA_FRAME f,float pixel,AQUA_HALF_IMAGE field){
    if(p.y>=-.004 || pixel>=.009 || f.focus.w<=0.)return 0.;
    float depth=-p.y;
    float2 entry=p.xz-depth*sunTravel(float2(0.,0.),f);
    float size=windMapWidth(field);
    float step=gridStep(f);
    float2 offset=(entry-gridCenter(f))/step;
#if CAUSTIC_MODE == 0 || CAUSTIC_MODE == 4
    const int radius=3;
#else
    const int radius=6;
#endif
    // Include the support of the filter as well as lateral travel.
    float pitch=max(max(.85*step,pixel),.061*depth/(radius-1.));
    float border=.5*size-max(abs(offset.x),abs(offset.y))-radius*pitch/step;
#if CAUSTIC_MODE == 0
    // Ease out well before the snapped grid edge crosses a visible crest.
    float coverage=smoothstep(2.,96.,border);
#else
    float coverage=smoothstep(2.,14.,border);
#endif
    float fade=f.focus.w*coverage*smoothstep(.004,.021,depth)*(1.-smoothstep(.002,.009,pixel));
    if(fade<=0.)return 0.;
    float2 origin=offset+.5*size+.5;
    int extent=radius;
#ifdef __METAL_VERSION__
    float bound=beamBound(field,origin,radius*pitch/step);
    if(bound==0.)return 0.;
    // The quadratic kernel is zero beyond 1.5 sample spacings. A ray
    // three steps away must therefore travel at least 1.5 to contribute.
    // Round both cutoffs down a little for the half-precision sampler.
    float travel=bound*depth/pitch;
    extent=travel<.49?1:(travel<1.49?2:radius);
#endif
#ifdef __METAL_VERSION__
    float delta=extent==1 ? sumBeams<1>(field,origin,pitch,step,depth) :
                extent==2 ? sumBeams<2>(field,origin,pitch,step,depth) :
                            sumBeams<3>(field,origin,pitch,step,depth);
#else
    float delta=0.;
    // Trace the bundle to this receiver's horizontal slice. Subtract the
    // flat reference per ray so dry samples and flat water contribute zero.
    for(int y=-extent;y<=extent;y++){
        for(int x=-extent;x<=extent;x++){
            float2 i=float2(x,y);
            float3 beam=pixelTap(field,origin+i*(pitch/step)).xyz;
            float2 hit=beamWeight(i+beam.xy*(depth/pitch));
            float2 base=beamWeight(i);
            delta+=beam.z*(hit.x*hit.y-base.x*base.y);
        }
    }
#endif
    return fade*clamp(.18*delta,-.067,.21);
}
