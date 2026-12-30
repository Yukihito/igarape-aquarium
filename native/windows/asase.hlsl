// Stage 1. Matte study colours expose geometry and horizon alignment.
// Keep the sprig alpha, which defines silhouettes in both passes.
struct Point {
    float4 pos : SV_Position;
    float3 world : TEXCOORD0;
    float3 normal : TEXCOORD1;
    float2 uv : TEXCOORD2;
    nointerpolation float kind : TEXCOORD3;
    float lateral : TEXCOORD4;
    float3 tint : COLOR;
};
Screen backdrop(uint i : SV_VertexID){
    float2 p=float2((i<<1)&2,i&2);
    Screen s={float4(p*float2(2,-2)+float2(-1,1),0,1),p};
    return s;
}
float4 daylight(Screen s):SV_Target {
    float3 dir=ray(s.uv,f);
    float nearSun=saturate(dot(dir,f.light.xyz));
    float3 sky=lerp(float3(.91,.93,.92),float3(.38,.64,.86),sqrt(saturate(dir.y)));
    sky+=float3(.24,.17,.09)*pow(nearSun,9.)+.55*pow(nearSun,480.);
    return float4(sky,1.);
}
Point street(AquaVertex a){
    Point v={submergedClip(a.position,f),a.position,a.normal,a.uv,a.material,a.motion,a.tint};
    return v;
}
Point sun(AquaVertex a){
    Point v=street(a);
    v.pos=float4(shadowPosition(a.position,f),1.);
    return v;
}
void cutout(Point v){
    clip(pigment.Sample(skin,v.uv).a-.51);
}
float visibility(float3 p){
    float3 q=shadowPosition(p,f);
    float2 uv=q.xy*float2(.5,-.5)+.5;
    float t=0;
    [unroll] for(int j=-1;j<=1;j++) [unroll] for(int i=-1;i<=1;i++)
        t+=shadow.SampleCmpLevelZero(pcf,uv+float2(i,j)/2048.,q.z-.00038);
    float edge=smoothstep(.79,.995,max(abs(q.x),abs(q.y)));
    return lerp(t/9.,1.,edge);
}
float3 lightAt(Point v,float3 base){
    float3 n=normalize(v.normal);
    if(dot(n,f.eyeTime.xyz-v.world)<0.)n=-n;
    float sunAmount=saturate(dot(n,f.light.xyz))*visibility(v.world+n*.002);
    float3 sky=float3(.48,.54,.62)*(.62+.38*saturate(n.y*.5+.5));
    float3 c=base*(sky+float3(.86,.75,.58)*sunAmount);
    float dist=distance(v.world,f.eyeTime.xyz);
    float fog=1.-exp(-dist*.009);
    return lerp(c,float3(.85,.90,.93),fog);
}
float4 surface(Point v):SV_Target{
    float k=v.kind;
    float3 c=float3(.81,.79,.73);
    if(k==ShorePavement){
        float d=abs(abs(v.lateral)-3.22);
        float aa=max(.0003,.55*fwidth(v.lateral));
        float stripe=saturate((.075+aa-d)/(2.*aa))-saturate((aa-.075-d)/(2.*aa));
        c=lerp(float3(.69,.69,.67),float3(.99,1.,.98),stripe);
        float pit=smoothstep(-.01,.025,v.uv.x);
        c=lerp(c,float3(.68,.53,.37),pit);
        c*=lerp(.72,1.,smoothstep(-.12,.006,v.world.y));
    }else if(k==ShoreSoil)c=float3(.43,.40,.30);
    else if(k==ShoreStone||k==ShoreGrit)c=float3(.52,.48,.42);
    else if(k==ShoreButterbur||k==ShoreCrownLeaf||k==ShoreShootLeaf||k==ShoreUnderstorey)
        c=lerp(float3(.24,.40,.19),float3(.61,.71,.34),saturate(v.tint.g));
    else if(k==ShoreBark||k==ShoreTwig||k==ShoreCutWood||k==ShoreLitter)c=float3(.36,.28,.21);
    else if(k==ShoreWindow)c=float3(.34,.43,.49);
    else if(k==ShoreCable)c=float3(.085,.093,.10);
    else if(k==ShoreManhole)c=float3(.28,.26,.23);
    else if(k==ShorePole||k==ShoreSteel||k==ShoreTransformer)c=float3(.48,.49,.47);
    else if(k==ShoreBuilding)c=float3(.87,.87,.83);
    else if(k==ShoreRailing||k==ShorePorcelain)c=float3(.94,.94,.90);
    return float4(lightAt(v,c),1.);
}
float4 foliage(Point v):SV_Target{
    float4 leaf=pigment.Sample(skin,v.uv);
    clip(leaf.a-.45);
    float3 c=lerp(float3(.16,.29,.14),float3(.56,.71,.33),saturate(leaf.g*1.5));
    return float4(lightAt(v,c),1.);
}
