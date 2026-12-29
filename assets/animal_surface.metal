// Vertex output, screen triangle and pigment noise shared by both viewers.
struct Surface {
    float4 clip [[position]];
    float3 world,normal;
    // MSAA can cover a subpixel spine or fan without covering the pixel
    // centre. Extrapolating there can turn the diameter negative and
    // amplify transmitted light. Keep both pigment and section data
    // inside the triangle, leaving position derivatives centre-based.
    float3 tint [[centroid_perspective]];
    float3 local;
    float2 uv [[centroid_perspective]];
    float kind [[flat]];
    half4 restNormalId;
    half compression;
    half3 trunkAxis;
};

struct Screen {
    float4 clip [[position]];
    float2 uv;
};
vertex Screen fullScreen(uint id [[vertex_id]]) {
    float2 p=float2((id<<1)&2,id&2);
    return {float4(p*float2(2,-2)+float2(-1,1),1,1),p};
}

float3 random3(float2 cell) {
    uint2 p=as_type<uint2>(int2(cell));
    uint n=p.x*1597334677u+p.y*3812015801u;
    n=(n^(n>>16))*0x7feb352du;
    n=(n^(n>>15))*0x846ca68bu;
    n^=n>>16;
    return float3(n&1023u,(n>>10)&1023u,n>>20)*float3(1./1024.,1./1024.,1./4096.);
}
float3 noise3(float2 p) {
    float2 c=floor(p),a=fract(p);
    a=a*a*(3.-2.*a);
    return mix(mix(random3(c),random3(c+float2(1,0)),a.x),
               mix(random3(c+float2(0,1)),random3(c+1.),a.x),a.y);
}
float noise(float2 p) {
    return noise3(p).x;
}
float fbm(float2 p) {
    return .56*noise(p)+.27*noise(float2(p.y,-p.x)*2.13+7.1)+.17*noise(p*4.57);
}
