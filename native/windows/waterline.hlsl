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

// Both presets shade the dry part at its true height. A narrow, uneven
// saturated rim marks the contact with the surface even when the reflection
// is the same concrete. Filter it away as the footprint grows.
float3 dampCurb(float3 color, Surface v, float rise) {
    float3 p = v.world;
    float3 n = normalize(v.normal);
    float side = 1. - abs(n.y);
    float pixel = max(.00005, fwidth(p.y));
    float grit = noise(p.xz*156. + p.y*float2(124.,-111.)) - .5;
    float fringe = .005 + .002*grit + .004*(noise(p.xz*46.)-.5);
    float wet = 1.-smoothstep(fringe-.003-pixel,fringe+.004+pixel,p.y);
    float detail = 1.-smoothstep(.001,.005,length(fwidth(p)));
    // On receding faces the pores in the cast concrete collapse into
    // streaks. Cross the grain at a finer scale in the local face plane.
    float2 along = normalize(float2(-n.z,n.x)+float2(.00001,0.));
    float2 st = float2(dot(p.xz,along),p.y);
    float2 uv = float2(.8*st.x-.6*st.y,.6*st.x+.8*st.y)/.32;
    float3 aggregate = poleColor.Sample(groundTile,uv).rgb-float3(.683,.655,.62);
    color *= 1.+side*detail*(1.65*aggregate+.095*grit);
    // Damp concrete darkens gradually from above. The lower, submerged
    // edge picks up a little light from the surface, especially at a slant.
    float level = p.y-rise;
    float lip = 1.-smoothstep(0.,.0016+pixel,abs(level+.001));
    float skim = 1.-saturate(normalize(f.eyeTime.xyz-p).y);
    color *= 1.-side*(.215*wet+.055*(1.-smoothstep(0.,.003+pixel,abs(level))));
    color += side*lip*saturate(.0016/pixel)*(.014+.043*skim)*float3(.84,.94,1.);
    return color;
}
