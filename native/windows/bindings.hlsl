struct AquaVertex {
    float3 position : POSITION;
    float3 normal : NORMAL;
    float2 uv : TEXCOORD0;
    float material : TEXCOORD1;
    float animal : TEXCOORD2;
    float3 tint : COLOR;
    float motion : TEXCOORD3;
    float2 jawGill : TEXCOORD4;
};
struct Surface {
    float4 clip : SV_Position;
    float3 world : TEXCOORD0;
    float3 normal : TEXCOORD1;
    centroid float3 tint : COLOR;
    float3 local : TEXCOORD2;
    centroid float2 uv : TEXCOORD3;
    nointerpolation float kind : TEXCOORD4;
    float4 restNormalId : TEXCOORD5;
    float compression : TEXCOORD6;
    float3 trunkAxis : TEXCOORD7;
};
struct Screen { float4 clip : SV_Position; float2 uv : TEXCOORD0; };
Texture2D pigment : register(t0);
Texture2D<float> shadow : register(t1);
SamplerState skin : register(s0);
SamplerComparisonState pcf : register(s1);
float2 copysign(float2 x,float2 y) {
    return asfloat((asuint(x)&0x7fffffffu) | (asuint(y)&0x80000000u));
}
Screen fullScreen(uint id : SV_VertexID) {
    float2 p=float2((id<<1)&2,id&2);
    Screen result={float4(p*float2(2,-2)+float2(-1,1),1,1),p};
    return result;
}
float3 pigmentSample(Texture2D tile,float2 uv){
    return tile.Sample(skin,uv).rgb;
}
