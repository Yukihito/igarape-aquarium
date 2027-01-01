#if TISSUE_MODE
float4 tissueSun(float3 world){
    float3 q=specimenLightPosition(world,f);
    return float4(q.xy*float2(.5,-.5)+.5,q.z,1.8);
}
#endif
float4 specimenBackdrop(Screen s) : SV_Target {
    return backdropColor(s,f);
}
float4 specimenShadow(AquaVertex a) : SV_Position {
    return float4(specimenLightPosition(specimenPose(a).world,f),1.);
}
Surface specimenVertex(AquaVertex a) {
    return projectSpecimen(specimenPose(a),f);
}
float4 specimenFragment(Surface v) : SV_Target {
    return shadeSpecimen(v,f,pigment,shadow);
}
