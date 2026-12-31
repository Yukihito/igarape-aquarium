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
                      texture2d<half,access::write> slope [[texture(0)]],
                      texture2d<half,access::write> curvature [[texture(1)]],
                      texture2d<float> line [[texture(2)]]){
    float spacing=gridStep(f);
    float2 p=gridCenter(f)+(float2(id)-.5*float(slope.get_width()))*spacing;
    if(!waveVisible(p,f))return;
    WindSurface w=windWaves(p,f.eyeTime.w,line,packets,spacing);
    slope.write(half4(float4(w.slope,w.energy)),id);
    curvature.write(half4(float4(w.curvature,causticGain(p,f.eyeTime.w,w.energy))),id);
}
