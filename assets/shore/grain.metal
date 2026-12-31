// Independent, unit-variance samples for three successive grain patterns.
// Pixel coordinates keep them off the world geometry and out of reflections.
float grainSample(uint2 pixel,uint3 seeds,float3 weights){
    uint3 h=(pixel.x*1597334677u+pixel.y*3812015801u)^seeds;
    h=(h^(h>>16))*0x7feb352du;
    h=(h^(h>>15))*0x846ca68bu;
    float3 values=float3(h>>8)*(1./16777216.)-.5;
    return dot(values,weights)*sqrt(12.);
}
float filmGrain(uint2 pixel,float time,float luminance){
    // Quadratic B-spline in simulation time. Normalise the power so the
    // grain doesn't pulse as we cross from one pattern to the next.
    float clock=time*22.;
    float t=fract(clock);
    float3 weights=normalize(float3(.5*(1.-t)*(1.-t),.5+t-t*t,.5*t*t));
    uint3 seeds=(uint(clock)+uint3(0,1,2))*2798796415u;
    // Give adjacent pixels a little shared grain without a repeating tile.
    uint2 dx=uint2(1,0),dy=uint2(0,1);
    float neighbors=grainSample(pixel-dx,seeds,weights)+grainSample(pixel+dx,seeds,weights)
                   +grainSample(pixel-dy,seeds,weights)+grainSample(pixel+dy,seeds,weights);
    float grain=.933*grainSample(pixel,seeds,weights)+.18*neighbors;
    float response=smoothstep(.01,.19,luminance)*(1.-smoothstep(.45,.99,luminance));
    return grain*response;
}
