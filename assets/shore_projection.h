// Shared between Metal and HLSL. Keep perspective, water depth and the
// sun projection in lockstep, including their opposite depth conventions.
#ifdef __METAL_VERSION__
#define SHORE_FRAME constant AquaFrame&
#define SHORE_CONST constant
#else
#define SHORE_FRAME AquaFrame
#define SHORE_CONST static const
#endif
float3 ray(float2 uv,SHORE_FRAME f) {
    float2 p=(uv-.5)*float2(2,-2)*f.upTan.w;
    return normalize(f.forward.xyz+f.rightAspect.xyz*p.x*f.rightAspect.w+f.upTan.xyz*p.y);
}
// Reversed floating-point depth keeps centimetres distinct at the far
// balconies, even with a near plane close enough to inspect the puddles.
SHORE_CONST float depthScale=.015;
// Keep the outermost roofs in range from either end of the walk.
SHORE_CONST float depthBias=depthScale/400.;
float4 project(float3 p,SHORE_FRAME f) {
    float3 d=p-f.eyeTime.xyz;
    float z=dot(d,f.forward.xyz);
    return float4(dot(d,f.rightAspect.xyz)/(f.rightAspect.w*f.upTan.w),
                  dot(d,f.upTan.xyz)/f.upTan.w,depthScale-depthBias*z,z);
}
// Shear sun space so the shadow map's horizontal axes stay aligned with
// the pavement. High posts cast into the same map as the tiny swimmer.
float3 shadowPosition(float3 p,SHORE_FRAME f) {
    float2 xz=p.xz-p.y*f.light.xz/f.light.y;
    return float3((xz-f.lightRight.xz)/f.lightRight.w,0.94-p.y*.091);
}
// Fixed in road space. The two views share the same height convention.
float3 widePosition(float3 p,SHORE_FRAME f) {
    return float3((p.xz-p.y*f.light.xz/f.light.y)/float2(8.,20.),.94-p.y*.091);
}
float4 tissueSun(float3 world,SHORE_FRAME f){
    float3 q=shadowPosition(world,f);
    return float4(q.xy*float2(.5,-.5)+.5,q.z,.091*f.light.y);
}

float4 submergedClip(float3 p,SHORE_FRAME f){
    // Apparent depth of the submerged geometry at a flat air-water interface.
    float mu=abs(normalize(f.eyeTime.xyz-p).y);
    p.y*=p.y<0.?mu*rsqrt(.7778+mu*mu):1.;
    return project(p,f);
}
#undef SHORE_FRAME
#undef SHORE_CONST
