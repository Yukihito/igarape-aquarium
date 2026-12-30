// The street and the shell share the same pose and lighting space.
Texture2D leavesMap : register(t2);
Texture2D sandMap : register(t3);
Texture2D roadMap : register(t4);
SamplerState groundTile : register(s2);
struct Point {
    float4 pos : SV_Position;
    float3 world : TEXCOORD0;
    float3 normal : TEXCOORD1;
    float2 uv : TEXCOORD2;
    nointerpolation float kind : TEXCOORD3;
    float lateral : TEXCOORD4;
    float3 tint : COLOR;
};
float3 skyColor(float3 dir) {
    float nearSun=saturate(dot(dir,f.light.xyz));
    float3 sky=lerp(float3(.91,.93,.92),float3(.38,.64,.86),sqrt(saturate(dir.y)));
    sky+=float3(.24,.17,.09)*pow(nearSun,9.)+.55*pow(nearSun,480.);
    return sky;
}
float4 daylight(Screen s):SV_Target {
    return float4(skyColor(ray(s.uv,f)),1.);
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
    clip(leavesMap.Sample(skin,v.uv).a-.51);
}
float visibility(float3 p){
    float3 q=shadowPosition(p,f);
    float2 uv=q.xy*float2(.5,-.5)+.5;
    float extent=max(abs(q.x),abs(q.y));
    if(extent>=.996) return 1.;
    float t=0;
    [unroll] for(int j=-1;j<=1;j++) [unroll] for(int i=-1;i<=1;i++)
        t+=(2-abs(i))*(2-abs(j))*shadow.SampleCmpLevelZero(pcf,uv+float2(i,j)/2048.,q.z-.00022);
    // Use two blocker heights like the Metal sun map. A cable should
    // cast a much softer shadow on the sand than a nearby swimmer does.
    float shade=1.-t/16.;
    float high=1.-.5*(shadow.SampleCmpLevelZero(pcf,uv,q.z-.091*2.5)
                     +shadow.SampleCmpLevelZero(pcf,uv,q.z-.091*4.5));
    if(shade>0. && high>0.){
        float penumbra=0.;
        [unroll] for(int i=-3;i<=3;i++){
            float2 offset=float2(i*.35,sin(2.4*i)*.52);
            penumbra+=shadow.SampleCmpLevelZero(pcf,uv+.021*offset/f.lightRight.w,q.z-.00022);
        }
        shade=lerp(shade,.74*(1.-penumbra/7.),high);
    }
    return 1.-shade*(1.-smoothstep(lerp(.90,.58,high),.996,extent));
}
float3 lightAt(Point v,float3 base){
    float3 n=normalize(v.normal);
    if(dot(n,f.eyeTime.xyz-v.world)<0.)n=-n;
    float visible=visibility(v.world+n*.002);
    float sunAmount=saturate(dot(n,f.light.xyz))*visible;
    float3 sky=float3(.48,.54,.62)*(.62+.38*saturate(n.y*.5+.5));
    float3 c=base*(sky+float3(.86,.75,.58)*sunAmount);
    if(v.kind==ShorePavement || v.kind==ShoreStone || v.kind==ShoreGrit){
        float3 bed=base*(.64+.56*saturate(dot(n,f.light.xyz)));
        bed*=lerp(float3(1.,1.,1.),float3(.51,.575,.665),.72*(1.-visible));
        c=lerp(c,bed,1.-smoothstep(-.02,.015,v.world.y));
    }
    float dist=distance(v.world,f.eyeTime.xyz);
    float fog=1.-exp(-dist*.009);
    return lerp(c,float3(.85,.90,.93),fog);
}
// Triangular patch blending in the same world coordinates as Metal.
// Take gradients before the random offsets, including at grazing angles.
float3 gravel(Texture2D tile, float2 uv, float3 mean){
    float2 dx=ddx(uv),dy=ddy(uv);
    float2 grid=float2(uv.x-.57735*uv.y,1.1547*uv.y)*1.35;
    float2 q=frac(grid);
    float side=q.x+q.y>1.?1.:0.;
    float2 corner=floor(grid)+side, b=abs(q-side);
    float3 w=float3(1.-b.x-b.y,b);
    w=w*w*(3.-2.*w);
    w/=w.x+w.y+w.z;
    float2 d=float2(1.-2.*side,0);
    float3 c=w.x*tile.SampleGrad(groundTile,uv+random3(corner).xy,dx,dy).rgb
            +w.y*tile.SampleGrad(groundTile,uv+random3(corner+d).xy,dx,dy).rgb
            +w.z*tile.SampleGrad(groundTile,uv+random3(corner+d.yx).xy,dx,dy).rgb;
    return (c-mean)*rsqrt(dot(w,w));
}
float4 surface(Point v):SV_Target{
    float k=v.kind;
    float3 c=float3(.81,.79,.73);
    if(k==ShorePavement){
        float d=abs(abs(v.lateral)-3.22);
        float aa=max(.0003,.55*fwidth(v.lateral));
        float stripe=saturate((.075+aa-d)/(2.*aa))-saturate((aa-.075-d)/(2.*aa));
        c=lerp(float3(.69,.69,.67),float3(.99,1.,.98),stripe);
        float3 p=v.world;
        float wet=1.-smoothstep(-.018,.012,p.y);
        float3 stone=gravel(roadMap,p.xz/.49,float3(.678,.647,.608));
        float3 grit=gravel(sandMap,p.xz/.74,float3(.55,.44,.286));
        float scatter=noise(p.xz*12.)-.5;
        float patch=smoothstep(.28,.72,noise(p.xz*4.8)+.42*scatter);
        float3 sand=lerp(float3(.442,.341,.232),float3(.651,.532,.379),patch)+1.55*grit;
        float inset=v.uv.x+.07*scatter;
        float3 lip=float3(.32,.306,.278)+stone+.15*scatter;
        float3 hollow=lerp(lip,sand,smoothstep(.025,.138,inset));
        c=(c+stone*(.82-.50*stripe))*(1.-.25*wet);
        c=lerp(c,hollow,smoothstep(-.015,.015,inset)*smoothstep(0.,.014,v.uv.y));
    }else if(k==ShoreSoil)c=float3(.43,.40,.30);
    else if(k==ShoreStone||k==ShoreGrit){
        float3 w=v.normal*v.normal;
        w*=w;
        w/=max(dot(w,1.),.001);
        float3 p=v.world/.31;
        float3 rock=w.x*roadMap.Sample(groundTile,p.zy).rgb+w.y*roadMap.Sample(groundTile,p.xz).rgb
                   +w.z*roadMap.Sample(groundTile,p.xy).rgb;
        c=(v.tint+.70*(rock-float3(.678,.647,.608)))*(.68+.32*smoothstep(.43,.81,v.uv.y));
    }
    else if(k==ShoreButterbur||k==ShoreCrownLeaf||k==ShoreShootLeaf||k==ShoreUnderstorey)
        c=lerp(float3(.24,.40,.19),float3(.61,.71,.34),saturate(v.tint.g));
    else if(k==ShoreBark||k==ShoreTwig||k==ShoreCutWood||k==ShoreLitter)c=float3(.36,.28,.21);
    else if(k==ShoreWindow)c=float3(.34,.43,.49);
    else if(k==ShoreCable)c=float3(.085,.093,.10);
    else if(k==ShoreManhole)c=float3(.28,.26,.23);
    else if(k==ShorePole||k==ShoreSteel||k==ShoreTransformer)c=float3(.48,.49,.47);
    else if(k==ShoreBuilding)c=float3(.87,.87,.83);
    else if(k==ShoreRailing||k==ShorePorcelain)c=float3(.94,.94,.90);
    return float4(lightAt(v,c),v.world.y);
}
float4 foliage(Point v):SV_Target{
    float4 leaf=leavesMap.Sample(skin,v.uv);
    clip(leaf.a-.45);
    float3 c=lerp(float3(.16,.29,.14),float3(.56,.71,.33),saturate(leaf.g*1.5));
    return float4(lightAt(v,c),v.world.y);
}

// Keep the actual pose, including travel, bank and spine flex. Other
// animals are simulated by Rust but not drawn until their passes are ready.
Surface swimmer(AquaVertex a) {
    if (a.animal < 0. || a.animal >= AquaSwimWakes){
        Surface hidden=(Surface)0;
        hidden.clip=float4(0,0,-1,1);
        return hidden;
    }
    Surface v=deform(a);
    v.clip=submergedClip(v.world,f);
    return v;
}
float4 swimmerSun(AquaVertex a):SV_Position {
    if (a.animal < 0. || a.animal >= AquaSwimWakes) return float4(0,0,-1,1);
    return float4(shadowPosition(deform(a).world,f),1.);
}
float4 shell(Surface v):SV_Target {
    float3 viewDir=normalize(f.eyeTime.xyz-v.world), n=normalize(v.normal);
    if(dot(n,viewDir)<0.) n=-n;
    float shadeAmount=1.-visibility(v.world+n*.002);
    float alpha=v.world.y;
    float3 c=radiodontColor(v,n,viewDir,f.light.xyz,pigment,true,alpha,shadeAmount);
    c*=lerp(float3(1.,1.,1.),float3(.51,.575,.665),shadeAmount*.65);
    return float4(c,alpha);
}

Texture2DMS<float4,2> colorSamples : register(t7);
Texture2DMS<float,2> zSamples : register(t8);
RWTexture2D<float4> sceneOut : register(u0);
RWTexture2D<float> nearestOut : register(u1);

[numthreads(8,8,1)]
void resolveStreet(uint3 at:SV_DispatchThreadID){
    uint w,h;
    sceneOut.GetDimensions(w,h);
    if(at.x>=w || at.y>=h) return;
    uint2 p=at.xy;
    float4 a=colorSamples.Load(p,0), b=colorSamples.Load(p,1);
    // Reverse Z, including at a pebble or the edge of a kerb.
    nearestOut[p]=max(zSamples.Load(p,0),zSamples.Load(p,1));
    sceneOut[p]=.5*(a+b);
}

Texture2D<float4> sceneColor : register(t5);
Texture2D<float> sceneZ : register(t6);

// Apparent depth at the flat interface is already in submergedClip.
// Absorption, on the other hand, uses the true height below the surface.
float4 water(Screen s):SV_Target {
    float4 under=sceneColor.Load(int3(s.clip.xy,0));
    float3 dir=ray(s.uv,f);
    if(under.a>=0. || dir.y>=-.001) return float4(under.rgb,1.);
    float3 env=skyColor(dir*float3(1,-1,1));
    float fresnel=pow(1.-saturate(-dir.y),4.);
    float coverage=smoothstep(0.,.0015,-under.a);
    float depth=max(0.,-under.a-.10);
    float3 attenuated=under.rgb*exp(-float3(1.42,.53,.30)*depth);
    float3 submerged=lerp(attenuated,float3(.49,.625,.65),saturate(-under.a*.88));
    float3 c=lerp(submerged,env,.086+.73*fresnel);
    c+=max(env-.94,0.)*(.105+.35*fresnel);
    return float4(lerp(under.rgb,c,coverage),1.);
}
float4 beforeWater(Screen s):SV_Target {
    return float4(sceneColor.Load(int3(s.clip.xy,0)).rgb,1.);
}
float4 columnView(Screen s):SV_Target {
    float d=saturate(-sceneColor.Load(int3(s.clip.xy,0)).a/.32);
    return float4(d,d,d,1.);
}
float4 distanceView(Screen s):SV_Target {
    float z=sceneZ.Load(int3(s.clip.xy,0));
    float metres=depthScale/((z+depthBias)*dot(ray(s.uv,f),f.forward.xyz));
    float d=1./(1.+metres);
    return float4(d,d,d,1.);
}
