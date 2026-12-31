vertex MirrorSurface mirrorVertex(uint id [[vertex_id]],texture2d<half> wind [[texture(0)]],device const AquaVertex* mesh [[buffer(0)]],
                           constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]]) {
    Surface o=streetPose(mesh[id],poses,f,wind);
    o.clip=project(o.world*float3(1,-1,1),f);
    return {o.clip,o.world,o.normal,o.tint,o.local,o.uv,o.kind,o.restNormalId,o.compression,o.trunkAxis,{o.world.y}};
}
vertex Surface worldVertex(uint id [[vertex_id]],texture2d<half> wind [[texture(0)]],device const AquaVertex* mesh [[buffer(0)]],
                           constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]],constant AquaFeet& feet [[buffer(4)]],
        constant AquaPlates& plates [[buffer(5)]]) {
    Surface o=streetPose(mesh[id],poses,f,wind,&feet,&plates);
    o.clip=submergedClip(o.world,f);
    return o;
}
