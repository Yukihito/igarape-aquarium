// The inspection camera has no waterline, refraction or depth of field.
fragment float4 specimenBackdrop(Screen s [[stage_in]],constant AquaFrame& f [[buffer(1)]]){
    return backdropColor(s,f);
}
vertex float4 specimenShadow(uint i [[vertex_id]],device const AquaVertex *mesh [[buffer(0)]],
        constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]],constant AquaFeet& feet [[buffer(4)]],
        constant AquaPlates& plates [[buffer(5)]]){
    Surface v=specimenPose(mesh[i],f,poses,feet,plates);
    return float4(specimenLightPosition(v.world,f),1.);
}
vertex Surface specimenVertex(uint i [[vertex_id]],device const AquaVertex *mesh [[buffer(0)]],
        constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]],constant AquaFeet& feet [[buffer(4)]],
        constant AquaPlates& plates [[buffer(5)]]){
    Surface v=specimenPose(mesh[i],f,poses,feet,plates);
    return projectSpecimen(v,f);
}
fragment float4 specimenFragment(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
        texture2d<float> pigment [[texture(0)]],depth2d<float> shadow [[texture(1)]]){
    return shadeSpecimen(v,f,pigment,shadow);
}
