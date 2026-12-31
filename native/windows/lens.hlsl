// The world retains signed physical height. Only the developed image
// repurposes alpha as the signed radius of the circle of confusion.
Texture2D sceneColor : register(t23);
Texture2D<float> sceneZ : register(t24);
Texture2D air : register(t42);
Texture2D glow : register(t43);
Texture2D lensImage : register(t44);
StructuredBuffer<float4> eye : register(t45);
SamplerState nearestLens : register(s6);
SamplerState darkBorder : register(s7);

// @AIR_LENGTH
float2 shafts(Screen v):SV_Target {
    // @SHAFTS
}
// @SCATTER
float4 extractSun(Screen v):SV_Target {
    float2 xy=(v.uv-.5)*sunWidth;
    // @EXTRACT
    return source.xxxx;
}
// @OPTICAL

// A single group owns both histories. Read the last accepted pair and
// write the other one. The camera can still refocus while time is frozen.
cbuffer Meter : register(b5) { float2 lens; uint fresh; uint readPair; };
RWStructuredBuffer<float4> historyBuffer : register(u0);
groupshared float4 sums[256];
[numthreads(256,1,1)]
void adaptEye(uint id:SV_GroupIndex) {
    float4 history=fresh?float4(-1,1,0,1):historyBuffer[readPair];
    float focusDistance=fresh?0.:historyBuffer[readPair+1].x;
    // @METER
    if(id==0) {
        historyBuffer[2-readPair]=history;
        historyBuffer[3-readPair]=float4(focusDistance,0,0,0);
    }
}
// @FOCUS
float4 water(Screen v):SV_Target {
    float4 scene=sceneColor.Load(int3(v.clip.xy,0));
    float3 c=scene.rgb;
    float3 dir=ray(v.uv,f);
    float z=sceneZ.Load(int3(v.clip.xy,0));
    float focusDistance=depthOn?eye[1].x:0.;
    float4 exposure=adaptOn?eye[0]:float4(0,1,0,1);
    // @OPTICS
    // @COMPOSITE
}
float4 develop(Screen v):SV_Target {
    // @DEVELOP
}
