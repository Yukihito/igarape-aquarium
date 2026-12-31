// Project each exposed face in its own plane so the fine pebbles do not
// stretch into streaks on the steep lip or the sides of loose fragments.
float3 projectionWeights(float3 n){
    float3 w=n*n;
    w*=w;
    return w/(w.x+w.y+w.z);
}
float3 stoneFace(float3 p,float3 n,texture2d<float> color){
    float3 w=projectionWeights(n);
    return color.sample(stoneSampler,p.zy).rgb*w.x+color.sample(stoneSampler,p.xz).rgb*w.y
          +color.sample(stoneSampler,p.xy).rgb*w.z;
}

// Match the three albedo projections on loose stone. Lift each pair of
// slopes into world space, then keep only the component along the surface.
float3 stoneNormal(float3 p,float3 n,texture2d<float> detail){
    float3 w=projectionWeights(n);
    float2 x=detail.sample(stoneSampler,p.zy).rg-.5;
    float2 y=detail.sample(stoneSampler,p.xz).rg-.5;
    float2 z=detail.sample(stoneSampler,p.xy).rg-.5;
    float3 g=w.x*float3(0.,x.y,x.x)+w.y*float3(y.x,0.,y.y)+w.z*float3(z,0.);
    return normalize(n-.84*(g-n*dot(g,n)));
}

float sandLight(float3 n,float3 light){
    return .64+.56*saturate(dot(n,light));
}
float3 fracture(float3 p,float3 n,float3 light,float2 cut,float fill,texture2d<float> asphalt,
                texture2d<float> silt,texture2d<float> siltDetail){
    float inset=max(cut.x,0.);
    float pockets=fbm(p.xz*12.)-.5;
    Grain sand=groundGrain(p.xz/.74,siltMean,silt,siltDetail);
    float scatter=.093*pockets+.054*(sand.color.a-.5);
    float apron=smoothstep(.028,.138,inset+scatter+.24*fill);
    float3 bed=mix(float3(.442,.341,.232),float3(.651,.532,.379),
                   smoothstep(.28,.72,fbm(p.xz*4.8)+.42*pockets));
    bed+=(sand.color.rgb-siltMean)*1.63;
    float occlusion=mix(1.,sand.detail.a,.72);
    float3 face=grainNormal(n,sand,.80*apron);
    // |scatter| <= .0735. Past 32 cm the apron and the depth fade
    // are saturated and even the last trace of exposed gravel is gone.
    if(simd_all(inset>=.32))return bed*occlusion*sandLight(face,light);
    float3 gravel=stoneFace(p/.84,n,asphalt)-roadMean;
    float3 aggregate=float3(.32,.306,.278)+gravel*.94+.19*pockets;
    // A dark binder course above lighter crushed stone. Measure from
    // the local paving, so the layer follows the buckled road surface.
    float depth=cut.y+.032*pockets+.049*gravel.r;
    aggregate*=.82+.30*smoothstep(.034,.070,depth);
    // Pale crushed fines are mixed with the sand near the loose edge.
    float fines=fill*(1.-smoothstep(.02,.32,inset));
    bed+=fines*(float3(.065,.101,.139)+.32*gravel);
    bed*=occlusion;
    float3 c=mix(aggregate,bed,apron)*sandLight(face,light);
    return c*(.82+.18*smoothstep(.035,.21,inset+scatter+.21*fill));
}
