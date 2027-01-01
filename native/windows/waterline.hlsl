// Project entire bank faces in one space. Bending only their submerged
// vertices moves the interpolated y=0 contour away from the physical one.
// DXR already bends the sightline there. The cached road and underwater
// animals still use their existing apparent-depth passes.
float4 bankClip(float3 position, AquaVertex a) {
    float k = a.material;
    // Fully submerged litter and stones must stay with the cached road.
    bool crossingStone = (k == ShoreStone || k == ShoreGrit) && a.motion > 0.;
    if (k == ShoreCurb || k == ShoreSoil || shoreWind(k) || k == ShoreBark || crossingStone)
        return project(position,f);
    return submergedClip(position,f);
}
