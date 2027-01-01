kernel void plantWind(uint2 id [[thread_position_in_grid]],constant AquaFrame& f [[buffer(0)]],
                      texture2d<half,access::write> field [[texture(0)]]){
    float2 uv=(float2(id)+.5)/float2(field.get_width(),field.get_height())-.5;
    field.write(half4(plantResponse(uv,f.eyeTime.w)),id);
}

static_assert(AquaPacketsPerGust==2+2*4,"Two leading trains and two generations of four");
kernel void prepareWind(uint lane [[thread_position_in_grid]],constant AquaFrame& f [[buffer(0)]],
                        device AquaWindPacket* packets [[buffer(1)]]){
    packets[lane]=windPacket(lane,f.eyeTime.w);
}

kernel void waveField(uint2 id [[thread_position_in_grid]],constant AquaFrame& f [[buffer(0)]],
                      constant AquaWindPacket* packets [[buffer(1)]],
                      uint lane [[thread_index_in_simdgroup]],
                      uint group [[simdgroup_index_in_threadgroup]],
                      uint count [[simdgroups_per_threadgroup]],
                      constant AquaWaves& steps [[buffer(2)]],
                      constant AquaWake *wakes [[buffer(3)]],
                      texture2d<half,access::write> slope [[texture(0)]],
                      texture2d<half,access::write> beams [[texture(1)]],
                      texture2d<float> line [[texture(2)]]){
    float spacing=gridStep(f);
    float2 p=gridCenter(f)+(float2(id)-.5*float(slope.get_width()))*spacing;
    // A wave outside the view can still illuminate the visible bed.
    WindSurface w=windWaves(p,f.eyeTime.w,line,packets,spacing);
    slope.write(half4(float4(w.slope,w.energy)),id);
    float2 normalXZ=w.slope+contactWaves(p,f,steps,wakes,line).xy;
    half4 beam=half4(lightBeam(normalXZ,waterline(line,p).x,f));
    // Reduce the stored half values, so rounding cannot shrink the bound.
    // Every lane reaches the barrier, including dry and off-screen cells.
    threadgroup half peaks[AquaBeamTile*AquaBeamTile];
    half peak=simd_max(max(abs(beam.x),abs(beam.y)));
    if(lane==0)peaks[group]=peak;
    threadgroup_barrier(mem_flags::mem_threadgroup);
    for(uint i=0;i<count;i++)peak=max(peak,peaks[i]);
    beam.w=peak;
    beams.write(beam,id);
}
