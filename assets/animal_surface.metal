// Vertex output, screen triangle and texture sampling shared by both viewers.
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

float3 pigmentSample(texture2d<float> tile,float2 uv){
    constexpr sampler skin(address::mirrored_repeat,filter::linear,mip_filter::linear,max_anisotropy(4));
    return tile.sample(skin,uv).rgb;
}
