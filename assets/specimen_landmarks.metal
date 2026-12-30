// Offline only. Sample the exact surface passed to the inspection camera.
kernel void specimenLandmarks(device const AquaVertex *points [[buffer(0)]],
                              constant AquaFrame& frame [[buffer(1)]],
                              constant AquaPose *poses [[buffer(2)]],
                              device float *out [[buffer(3)]],
                              constant AquaFeet& feet [[buffer(4)]],
                              constant AquaPlates& plates [[buffer(5)]],
                              uint i [[thread_position_in_grid]]) {
    Surface v = specimenPose(points[i],frame,poses,feet,plates);
    float3 normal = normalize(v.normal);
    for (uint k=0;k<3;k++) {
        out[6*i+k] = v.world[k];
        out[6*i+3+k] = normal[k];
    }
}
