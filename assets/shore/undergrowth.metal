float3 forestFloor(float3 p,float3 n,float3 light,float2 st,float slope,
                   texture2d<float> humus,texture2d<float> soilDetail){
    Grain earth=groundGrain(st/1.05,float3(.39,.32,.255),humus,soilDetail);
    float3 face=grainNormal(n,earth,.52);
    float wet=1.-smoothstep(.0,.083,p.y+.026*(earth.color.a-.5));
    float moss=smoothstep(.48,.78,fbm(st*1.66)+.18*(earth.color.a-.5));
    float3 c=earth.color.rgb*mix(float3(1.),float3(.74,.98,.55),moss);
    c*=earth.detail.a*(.74+.33*saturate(dot(face,light))-.12*slope);
    c*=mix(float3(1.),float3(.64,.65,.66),wet);
    return c;
}
