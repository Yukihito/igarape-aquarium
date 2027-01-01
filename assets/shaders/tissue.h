// Observation overrides (experiment 16). Zero uses the viewer's normal
// sampling budget. Keep the former material available as an explicit control.
#ifndef TISSUE_MODE
#define TISSUE_MODE 0
#endif
#define TISSUE_FIN_ONLY 1
#define TISSUE_SKIN_ONLY 2
#define TISSUE_BASE 6
#if TISSUE_MODE != TISSUE_BASE
// Both viewers supply their existing sun projection. xy is normalized
// texture space, z is depth, w is the depth change per metre towards light.
float4 tissueSun(float3 world,AQUA_FRAME f);

float tissueVisibility(AQUA_DEPTH map,float2 uv,float z){
#ifdef __METAL_VERSION__
    constexpr sampler pcf(filter::linear,compare_func::less_equal,address::clamp_to_edge);
    return map.sample_compare(pcf,uv,z);
#else
    return map.SampleCmpLevelZero(pcf,uv,z);
#endif
}

// Sample a neighbourhood of the illuminated surface in light space. The
// short probe tests direct visibility, the long one allows a local chord
// of tissue but rejects a more distant occluder. No history or screen blur.
float3 tissueLight(Surface v,float thickness,float incidence,float facing,float forward,
                   bool fin,AQUA_FRAME f,AQUA_DEPTH shadow,AQUA_INOUT(float) shade){
    float back=saturate(.32-.68*incidence);
    float rim=1.-facing;
    float path=thickness;
    if(fin){
        // More muscle at the middle of a blade than at either edge.
        float mid=saturate(4.*v.uv.x*(1.-v.uv.x));
        path*=mix(.78,1.14,mid);
    }
    float4 q=tissueSun(v.world,f);
    float3 pole=abs(f.light.y)>.95?float3(0,0,1):float3(0,1,0);
    float3 right=normalize(cross(pole,f.light.xyz));
    float2 dx=tissueSun(v.world+.001*right,f).xy-q.xy;
    float2 dy=tissueSun(v.world+.001*cross(f.light.xyz,right),f).xy-q.xy;
    float width=fin?mix(.78,2.45,saturate(path/7.)):mix(1.5,4.8,saturate(path/22.));
    float3 sum=float3(0.,0.,0.),weights=sum;
    float margin=min(min(q.x,q.y),min(1.-q.x,1.-q.y));
    float valid=smoothstep(.002,.035,margin);
    float reach=.001*min(fin?11.:32.,path);
#if TISSUE_MODE == 3
    const int taps=1;
#elif TISSUE_MODE == 4 || (!TISSUE_MODE && TISSUE_TAPS == 4)
    const int taps=4;
#else
    const int taps=12;
#endif
    // Fixed concentric quadrature: opposite samples cancel first-order
    // bias. Red has a broader profile than blue. Radii are in millimetres.
#ifndef __METAL_VERSION__
    [unroll]
#endif
    for(int i=0;i<taps;i++){
        float radius=taps==1?0.:(taps==4?.59:(i<4?.26:(i<8?.61:1.)));
        float angle=1.57079633*(i%4)+.39+.524*(i/4);
        float2 uv=q.xy+radius*width*(cos(angle)*dx+sin(angle)*dy);
        float nearZ=q.z-q.w*(fin?.00045:.0008);
        float farZ=nearZ-q.w*reach;
        float direct=tissueVisibility(shadow,uv,nearZ);
        float through=tissueVisibility(shadow,uv,farZ);
        float3 w=exp2(-radius*radius*float3(1.35,2.45,4.1));
        sum+=w*mix(direct,through,.32+.56*back);
        weights+=w;
    }
    float3 incoming=mix(1.-shade,sum/weights,valid);
    float3 tint=exp2(-path*(fin?float3(.16,.27,.43):float3(.155,.255,.39)));
    float3 transmitted=tint*back*(.13+.46*forward*forward)*(.27+.73*incoming);
    // A small, broad return from the tissue under the cuticle. Keep the
    // surface pigment, folds, glints and background coverage intact.
    float wrap=saturate((incidence+.57)/1.57);
    float3 diffuse=(1.-tint)*float3(.116,.086,.056)*(.35+.65*rim)
                   *(.29+.71*wrap)*incoming;
    shade*=1.-saturate(tint.g*(.22+.62*back)*(.32+.68*incoming.g));
    return transmitted+diffuse;
}
#endif
