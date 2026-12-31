// street::shoreline stores distance to exposed ground in RG8 at 1 cm
// spacing. Differentiate across a few cells to soften chipped edges.
// A weak gradient means two competing banks: fade the ambiguous image.
struct Bank {
    float2 normal;  // points into the water
    float distance;
    float gain;
};
float2 waterline(AQUA_IMAGE shoreline,float2 p){
#ifdef __METAL_VERSION__
    constexpr sampler s(coord::pixel,filter::linear,address::clamp_to_edge);
    float2 center=.5*float2(shoreline.get_width(),shoreline.get_height());
    return shoreline.sample(s,center+p*100.,level(0.)).rg*float2(.510,1.);
#else
    return shoreline.SampleLevel(waterSampler,.5+p*100./mapSize(shoreline),0).rg*float2(.510,1.);
#endif
}
Bank bankAt(AQUA_IMAGE shoreline,float2 p){
    float2 shore=waterline(shoreline,p);
    Bank bank={float2(0.,0.),shore.x,0.};
    if(shore.y>0. && shore.x<.46){
        float2 dx=float2(.025,0.);
        float2 g=float2(waterline(shoreline,p+dx).x-waterline(shoreline,p-dx).x,
                        waterline(shoreline,p+dx.yx).x-waterline(shoreline,p-dx.yx).x);
        float len=length(g);
        bank.normal=g/max(len,.0001);
        bank.gain=.68*shore.y*smoothstep(.012,.025,len)*(1.-smoothstep(.026,.46,shore.x));
    }
    return bank;
}
