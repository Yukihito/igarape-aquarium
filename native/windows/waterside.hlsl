// The reflection and refraction share a TLAS. The upward ray includes only
// the street, plants and cutout cards. Keep distant subpixel wires in the
// prefiltered mirror even on pixels inside the shore band.
struct ShoreHit {
    float distance;
    uint3 indices;
    float2 bary;
    bool card;
};

ShoreHit shoreHit(float3 origin, float3 direction, float start, float end) {
    RayDesc beam = {origin, start, direction, end};
    RayQuery<RAY_FLAG_NONE> q;
    q.TraceRayInline(world, RAY_FLAG_NONE, 1, beam);
    while (q.Proceed()) {
        if (q.CandidateType() != CANDIDATE_NON_OPAQUE_TRIANGLE) continue;
        uint3 ix = bedTriangle(q.CandidateInstanceID(), q.CandidatePrimitiveIndex());
        float2 b = q.CandidateTriangleBarycentrics();
        float2 uv = (1.-b.x-b.y)*mesh[ix.x].uv + b.x*mesh[ix.y].uv + b.y*mesh[ix.z].uv;
        if (leavesMap.SampleLevel(waterSampler, uv, 0).a >= .49) q.CommitNonOpaqueTriangleHit();
    }
    ShoreHit h = (ShoreHit)0;
    h.distance = end;
    if (q.CommittedStatus() == COMMITTED_TRIANGLE_HIT) {
        h.distance = q.CommittedRayT();
        h.indices = bedTriangle(q.CommittedInstanceID(), q.CommittedPrimitiveIndex());
        h.bary = q.CommittedTriangleBarycentrics();
        h.card = q.CommittedInstanceIndex() == 2;
    }
    return h;
}

float4 shoreColor(ShoreHit h, float3 origin, float3 direction) {
    Surface v = bedSurface(h.indices,h.bary,origin+direction*h.distance,false);
    if (h.card)
        return float4(foliage(v,leavesMap.SampleLevel(waterSampler,v.uv,0),f,shadow),1.);
    return streetColor(v,true);
}

float4 shoreMirror(float4 planar, float3 origin, float3 direction) {
    const float reach = 1.20;
    ShoreHit hit = shoreHit(origin,direction,.00025,reach);
    float weight = 1.-smoothstep(.60,reach,hit.distance);
    // If the virtual camera looked through a nearby leaf, the displaced
    // ray can reveal something behind it. Use the nearer of the two hits
    // to fade, so crossing the end of the short ray cannot switch the sky.
    if (weight < 1. && planar.a >= .01) {
        float2 crossing = f.eyeTime.xz + direction.xz * (f.eyeTime.y/direction.y);
        ShoreHit ghost = shoreHit(float3(crossing.x,0.,crossing.y),direction,.00025,reach);
        weight = max(weight,1.-smoothstep(.60,reach,ghost.distance));
    }
    if (weight <= 0.) return planar;
    if (hit.distance >= reach) hit = shoreHit(origin,direction,reach,400.);
    float4 revealed = 0.;
    if (hit.distance < 400.) revealed = shoreColor(hit,origin,direction);
    return lerp(planar,revealed,weight);
}

float4 reflectBank(float4 planar, float2 p, float3 outgoing, float3 view, float rise) {
    float3 origin = float3(p.x,0.,p.y) + view*(rise/view.y);
    float3 dx = ddx(origin), dy = ddy(origin);
    float3 rx = ddx(outgoing), ry = ddy(outgoing);
    float amount = (1.-smoothstep(.22,.48,waterline(shoreMap,p).x))
                 * smoothstep(.015,.085,outgoing.y);
    amount *= 1.-smoothstep(2.5,5.,length(origin-f.eyeTime.xyz));
    if (amount <= 0.) return planar;
    // Split a central sample continuously as the reflected footprint
    // stretches across a ripple. Keep the pair fixed in screen space.
    float sx = dot(rx,rx), sy = dot(ry,ry);
    float spread = .25*smoothstep(.0012,.004,sqrt(max(sx,sy)));
    if (spread <= 0.) return lerp(planar,shoreMirror(planar,origin,outgoing),amount);
    float3 offset = spread*(dx+.65*dy);
    float3 tilt = spread*(rx+.65*ry);
    float4 a = shoreMirror(planar,origin-offset,normalize(outgoing-tilt));
    float4 b = shoreMirror(planar,origin+offset,normalize(outgoing+tilt));
    return lerp(planar,.5*(a+b),amount);
}
