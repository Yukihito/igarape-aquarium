// The world retains signed physical height. Only the developed image
// repurposes alpha as the signed radius of the circle of confusion.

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
#ifndef SSAA_HEIGHT
#define SSAA_HEIGHT 0
#endif
float2 filmSize(Texture2D image);
float4 unblurred(float3 c,uint2 pixel);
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
// Integrate the footprint of one 4K pixel before grain. At 1.5x the
// overlap along each axis alternates 2:1 then 1:2. At 2x it is 1:1.
float4 filmPixel(uint2 p) {
#if SSAA_HEIGHT == 3240
    int2 q=(p*3u)/2u;
    float2 t=(1.+float2(p&1u))/3.;
#elif SSAA_HEIGHT == 4320
    int2 q=p*2u;
    float2 t=float2(.5,.5);
#else
    return lensImage.Load(int3(p,0));
#endif
#if SSAA_HEIGHT
    float4 a=lerp(lensImage.Load(int3(q,0)),lensImage.Load(int3(q+int2(1,0),0)),t.x);
    float4 b=lerp(lensImage.Load(int3(q+int2(0,1),0)),lensImage.Load(int3(q+1,0)),t.x);
    return lerp(a,b,t.y);
#endif
}
float2 filmSize(Texture2D image){
#if SSAA_HEIGHT
    return float2(3840,2160);
#else
    return mapSize(image);
#endif
}
float4 unblurred(float3 c,uint2 pixel){
#if SSAA_HEIGHT
    return float4(c,0.);
#else
    return finishFrame(c,pixel,f);
#endif
}
float4 develop(Screen v):SV_Target {
    // @DEVELOP
}
