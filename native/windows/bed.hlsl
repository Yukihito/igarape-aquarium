struct AquaSwimmerShadow { float4 center, belly[AquaBellyStations]; };
struct AquaPlume { float4 origin, axis, floor, load; };
struct AquaImprint { float4 site, cut; };
cbuffer Bed : register(b3) {
    AquaSwimmerShadow swimmers[AquaSwimWakes];
    float4 patches[AquaCrawlers];
    float4 printTime;
    AquaPlume plumes[AquaSiltCapacity];
};
Texture2D membraneMap : register(t37);
Texture2D printMap : register(t38);
Texture3D cloudField : register(t39);
Texture3D probes : register(t40);
StructuredBuffer<AquaImprint> marks : register(t41);

// @FILM
struct MembraneVertex {
    float4 clip : SV_Position;
    float span : TEXCOORD0;
    float incidence : TEXCOORD1;
    float height : TEXCOORD2;
};
MembraneVertex membraneVertex(AquaVertex a) {
    MembraneVertex result=(MembraneVertex)0;
    if(!freeBlade(a.material)){
        result.clip=float4(0,0,-1,1);
        return result;
    }
    Surface v=deform(a);
    // @FILM_VS
    result.clip=float4(uv*float2(2,-2)+float2(-1,1),0,1);
    result.span=v.uv.y;
    result.incidence=dot(normalize(v.normal),f.light.xyz);
    result.height=d.y;
    return result;
}
float2 membraneDepth(MembraneVertex v):SV_Target {
    // @FILM_PS
}

struct SiltVertex {
    float4 clip : SV_Position;
    float2 uv : TEXCOORD0;
    float3 sun : TEXCOORD1;
    float3 world : TEXCOORD2;
    nointerpolation float4 color : COLOR;
    float3 pattern : TEXCOORD3;
};
SiltVertex hiddenMote(){
    SiltVertex v=(SiltVertex)0;
    v.clip=float4(0,0,-1,1);
    return v;
}
SiltVertex siltVertex(uint corner:SV_VertexID,uint instance:SV_InstanceID){
    // @PLUME
    SiltVertex result={clip,uv,sun,surface,float4(color,saturate(alpha*fade)),pattern};
    return result;
}
float4 siltFragment(SiltVertex v):SV_Target {
    // @DUST
}

struct PrintVertex {
    float4 clip : SV_Position;
    float2 claw : TEXCOORD0;
    float load : TEXCOORD1;
};
// @PRINTS
PrintVertex printVertex(uint vid:SV_VertexID,uint id:SV_InstanceID){
    float now=printTime.x;
    // @IMPRINT
    PrintVertex result={float4(clip,0,1),1.95*u,load};
    return result;
}
float printRelief(PrintVertex v):SV_Target {
    // @PIT
}
// @SAND

#ifdef PROBE_LIGHT
// @PROBES
#endif
Surface creature(AquaVertex a){
    Surface v=deform(a);
    v.clip=submergedClip(v.world,f);
    return v;
}
float4 creatureSun(AquaVertex a):SV_Position {
    // Pikaia casts a shadow even though it uses the translucent colour pass.
    if(freeBlade(a.material))return float4(0,0,-1,1);
    return float4(shadowPosition(deform(a).world,f),1.);
}
float4 shell(Surface v):SV_Target {
    float3 p=v.world,n=normalize(v.normal),view=normalize(f.eyeTime.xyz-p),light=f.light.xyz;
    float3 c=v.tint,indirect=0.;
    float alpha=p.y;
    float shadeAmount=shade(p,n,false,shadow,f);
    // @ANIMALS
#ifdef PROBE_LIGHT
    // @FILL
#endif
    c+=focusedLight(p,max(.00006,length(fwidth(p.xz))*.64));
    if(p.y<0. && (trilobitePart(v) || v.kind==ShorePikaia))
        c*=swimmerLighting(p,f,membraneMap,false,shadeAmount);
    c*=lerp(1.,float3(.51,.575,.665),shadeAmount*.65);
    return float4(lerp(c+indirect,float3(.81,.88,.955),morningHaze(p,f)),alpha);
}
