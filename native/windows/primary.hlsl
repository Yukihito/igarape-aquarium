// Inline DXR. InstanceID indexes the first triangle in the grouped index buffer.
// InstanceIndex follows the CPU table: fixed, swaying, cutout, animals.
StructuredBuffer<AquaVertex> mesh : register(t100);
StructuredBuffer<uint> faces : register(t101);
StructuredBuffer<float3> posed : register(t102);
RaytracingAccelerationStructure world : register(t103);
Texture2D<float4> atlas : register(t2);
SamplerState linearEdge : register(s5);
RWStructuredBuffer<uint2> hits : register(u0);
cbuffer CameraSize : register(b13) { uint width, height; }

uint3 corners(uint base, uint tri) {
    uint first = (base + tri) * 3;
    return uint3(faces[first], faces[first+1], faces[first+2]);
}
float3 positionOf(uint group, uint i) {
    if (group == 0) return mesh[i].position;
    return posed[i];
}

[numthreads(8,8,1)]
void primary(uint2 p : SV_DispatchThreadID) {
    if (p.x >= width || p.y >= height) return;
    RayDesc beam;
    beam.Origin = f.eyeTime.xyz;
    beam.Direction = ray((float2(p)+.5)/float2(width,height),f);
    float z = dot(beam.Direction, f.forward.xyz);
    beam.TMin = depthScale/z;
    beam.TMax = 400./z;
    RayQuery<RAY_FLAG_NONE> q;
    q.TraceRayInline(world,RAY_FLAG_NONE,255,beam);
    while (q.Proceed()) {
        // Only leaf cards are non-opaque. Let the ray through their holes.
        if (q.CandidateType() == CANDIDATE_NON_OPAQUE_TRIANGLE) {
            uint3 tri = corners(q.CandidateInstanceID(),q.CandidatePrimitiveIndex());
            float2 b = q.CandidateTriangleBarycentrics();
            float2 uv = (1-b.x-b.y)*mesh[tri.x].uv+b.x*mesh[tri.y].uv+b.y*mesh[tri.z].uv;
            if (atlas.SampleLevel(linearEdge,uv,0).a >= .51) q.CommitNonOpaqueTriangleHit();
        }
    }
    uint2 result = 0;
    if (q.CommittedStatus() == COMMITTED_TRIANGLE_HIT) {
        uint3 tri = corners(q.CommittedInstanceID(),q.CommittedPrimitiveIndex());
        uint g = q.CommittedInstanceIndex();
        float3 a = positionOf(g,tri.x);
        float3 n = normalize(cross(positionOf(g,tri.y)-a,positionOf(g,tri.z)-a));
        if (dot(n,beam.Direction)>0.) n = -n;
        uint3 rgb = (uint3)round(saturate(.5+.5*n)*255.);
        // Keep metric distance as a float. Alpha encodes material + 1 (miss = 0).
        result = uint2(asuint(q.CommittedRayT()), ((uint(mesh[tri.x].material)+1)<<24) |
                       (rgb.x<<16) | (rgb.y<<8) | rgb.z);
    }
    hits[p.y*width+p.x] = result;
}
