[numthreads(64,1,1)]
void updateRayMesh(uint lane:SV_DispatchThreadID) {
    if(lane>=movingCount)return;
    uint i=movingIds[idStart+lane];
    AquaVertex a=sourceVertices[i];
    if(lane>=animalStart) posedVertices[i]=deform(a).world;
    else posedVertices[i]=street(a).world;
}
