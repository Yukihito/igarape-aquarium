// Waterline policy. Keep the three decisions together, but independent:
// a stone following the cached road can still need fresh colour at a ray hit.
bool bankStone(float k) {
    return k == ShoreStone || k == ShoreGrit;
}

bool physicalWithoutDXR(float k) {
    // A compressed face shifts the dry part of the kerb even in raster mode.
    return k == ShoreCurb;
}

// Both the raster pass and the ray lookup must project the whole object in
// one space. aggregate::mark_waterline sets motion on all vertices of a
// crossing stone. Fully submerged stones and litter follow the cached road.
float4 bankClip(float3 position, AquaVertex a) {
    float k = a.material;
    bool crossingStone = bankStone(k) && a.motion > 0.;
    if (k == ShoreCurb || k == ShoreSoil || shoreWind(k) || k == ShoreBark || crossingStone)
        return project(position,f);
    return submergedClip(position,f);
}

// A similar height at the soil / gravel seam does not identify the same
// surface. This includes fully submerged stones, regardless of projection.
bool needsHitColor(float k, float2 uv, float clipW, float rasterHeight, float hitY) {
    bool bank = k == ShoreSoil || k == ShoreCurb || k == ShoreStone || k == ShoreGrit;
    return bank || any(uv != saturate(uv)) || clipW <= 0. || rasterHeight >= 0. ||
           abs(rasterHeight - hitY) > .0025;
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
