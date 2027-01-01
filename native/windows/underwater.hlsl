// One interface crossing per wet pixel. RGB is pre-absorption radiance,
// alpha the height of the opaque endpoint used by the water column.
struct FilmHit {
    float t;
    uint3 indices;
    float2 bary;
};

float3 compositeFilm(FilmHit hit, float3 origin, float3 direction, float3 behind) {
    Surface v = bedSurface(hit.indices, hit.bary, origin + direction * hit.t, true);
    float4 tissue = shell(v);
    return lerp(behind, tissue.rgb, saturate(tissue.a));
}

float4 refractWater(Screen screen) : SV_Target {
    float4 scene = sceneColor.Load(int3(screen.clip.xy,0));
    float3 view = ray(screen.uv,f);
    if (scene.a >= 0. || view.y >= -.001) return scene;
    float2 p = f.eyeTime.xz - view.xz * (f.eyeTime.y / view.y);
    float4 wake = contactSurface(p,f,shoreMap);
    float4 wind = windSample(p,f,slopes,shoreMap,waveTable,false);
    float2 slope = wake.xy + wind.xy;
    float rise = bankElevation(p,view,wake,wind);
    float3 meniscus = curbMeniscus(p,view,rise);
    rise += meniscus.z;
    slope += meniscus.xy;
    float3 normal = normalize(float3(slope.x,1.,slope.y));
    RayDesc beam;
    beam.Origin = float3(p.x,0.,p.y) + view*(rise/view.y);
    beam.Direction = refract(view,normal,.75);
    beam.TMin = .00001;
    beam.TMax = 4.;
    RayQuery<RAY_FLAG_NONE> q;
    q.TraceRayInline(world,RAY_FLAG_NONE,255,beam);
    // Traversal order is arbitrary. Retain the nearest three membranes and
    // discard everything behind the committed hit, even if found earlier.
    FilmHit front = (FilmHit)0;
    front.t = beam.TMax;
    FilmHit middle = front, back = front;
    while (q.Proceed()) {
        if (q.CandidateType() != CANDIDATE_NON_OPAQUE_TRIANGLE) continue;
        uint3 tri = bedTriangle(q.CandidateInstanceID(),q.CandidatePrimitiveIndex());
        float2 b = q.CandidateTriangleBarycentrics();
        if (q.CandidateInstanceIndex() == 2) {
            float2 tc = (1.-b.x-b.y)*mesh[tri.x].uv + b.x*mesh[tri.y].uv + b.y*mesh[tri.z].uv;
            if (leavesMap.SampleLevel(waterSampler,tc,0).a < .51) continue;
        } else if (freeBlade(mesh[tri.x].material) || mesh[tri.x].material == ShorePikaia) {
            FilmHit h = {q.CandidateTriangleRayT(),tri,b};
            if (h.t < front.t) { back = middle; middle = front; front = h; }
            else if (h.t < middle.t) { back = middle; middle = h; }
            else if (h.t < back.t) back = h;
            continue;
        }
        q.CommitNonOpaqueTriangleHit();
    }
    if (q.CommittedStatus() != COMMITTED_TRIANGLE_HIT) return scene;
    float t = q.CommittedRayT();
    float3 hit = beam.Origin + t * beam.Direction;
    // Reuse the resolved opaque image, including sediment and MSAA, only
    // where it actually sees this surface. Wings are composited below.
    bool animal = q.CommittedInstanceIndex() == 3;
    uint3 tri = bedTriangle(q.CommittedInstanceID(),q.CommittedPrimitiveIndex());
    float4 clip = animal ? submergedClip(hit,f) : bankClip(hit,mesh[tri.x]);
    float2 uv = .5 + float2(.5,-.5) * clip.xy / max(.00001,clip.w);
    float4 projected = sceneColor.SampleLevel(waterSampler,uv,0);
    float3 rgb = projected.rgb;
    // The bank is drawn in physical space, whereas submerged gravel can
    // be displaced toward the eye. A height match alone may reuse the
    // colour of a neighbouring surface, leaving a second hollow pebble.
    float k = mesh[tri.x].material;
    bool bank = k == ShoreSoil || k == ShoreCurb || k == ShoreStone || k == ShoreGrit;
    if (bank || any(uv != saturate(uv)) || clip.w <= 0. || projected.a >= 0. ||
        abs(projected.a - hit.y) > .0025) {
        Surface v = bedSurface(tri,q.CommittedTriangleBarycentrics(),hit,animal);
        if (animal) rgb = shell(v).rgb;
        else if (v.kind == ShorePavement) rgb = liveRoad(v).rgb;
        else if (q.CommittedInstanceIndex() == 2)
            rgb = foliage(v,leavesMap.SampleLevel(waterSampler,v.uv,0),f,shadow);
        else {
            rgb = streetColor(v,false).rgb;
            if (k == ShoreCurb) rgb = dampCurb(rgb,v,rise);
        }
    }
    if (back.t < t) rgb = compositeFilm(back,beam.Origin,beam.Direction,rgb);
    if (middle.t < t) rgb = compositeFilm(middle,beam.Origin,beam.Direction,rgb);
    if (front.t < t) rgb = compositeFilm(front,beam.Origin,beam.Direction,rgb);
    // Keep the subpixel raster boundary at a receding waterline.
    return lerp(scene,float4(rgb,hit.y-rise),smoothstep(0.,.0025,-scene.a));
}
