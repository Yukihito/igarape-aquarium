// Blend overlapping patches of the same tile. Each lattice vertex
// chooses a fixed translation for both colour and relief. Differentiate the
// continuous coordinates before the jumps, including at grazing angles.
struct Grain { float4 color, detail; };
constexpr sampler stoneSampler(address::repeat,filter::linear,mip_filter::linear,max_anisotropy(4));
constant float3 roadMean=float3(.678,.647,.608);
constant float3 siltMean=float3(.55,.44,.286);
Grain groundGrain(float2 uv,float3 mean,texture2d<float> color,texture2d<float> detail){
    float2 dx=dfdx(uv),dy=dfdy(uv);
    float2 grid=float2(uv.x-.57735*uv.y,1.1547*uv.y)*1.35;
    float2 cell=floor(grid), q=fract(grid);
    float side=q.x+q.y>1.?1.:0.;
    float2 corner=cell+side;
    float2 b=abs(q-side);
    float3 w=float3(1.-b.x-b.y,b);
    w=w*w*(3.-2.*w);
    w/=w.x+w.y+w.z;
    float2 points[]={corner,corner+float2(1.-2.*side,0),corner+float2(0,1.-2.*side)};
    Grain g={float4(0.),float4(0.)};
    for(int i=0;i<3;++i){
        float2 at=uv+random3(points[i]).xy;
        g.color+=w[i]*color.sample(stoneSampler,at,gradient2d(dx,dy));
        g.detail+=w[i]*detail.sample(stoneSampler,at,gradient2d(dx,dy));
    }
    // Restore grain contrast where several unrelated patches overlap.
    float contrast=rsqrt(dot(w,w));
    float4 center=float4(mean,.5);
    g.color=saturate(center+(g.color-center)*contrast);
    g.detail.rg=saturate(.5+(g.detail.rg-.5)*contrast);
    return g;
}
float3 grainNormal(float3 n,Grain g,float strength){
    float2 slope=(g.detail.rg*2.-1.)*strength;
    return normalize(n-float3(slope.x,0,slope.y));
}

// Capillary darkening extends above the waterline. High grains shed their
// film first. The moving water surface still uses the true height in alpha.
float3 pavement(float3 p,float lateral,float3 n,float3 view,float3 light,float pixel,Grain g,
                float inset,float seam,texture2d<float> cracks){
    float dust=fbm(p.xz*1.37)-.5;
    float wear=fbm(p.xz*14.9)-.5;
    float hollow=.5-g.color.a;
    float fissure=crack(p.xz,pixel,hollow,cracks);
    // Open the existing fissures at the lip. Continue the two ends of
    // the split through the surrounding paving, fading into hairlines.
    float rim=smoothstep(-.26,-.01,inset);
    fissure=min(1.,fissure*(1.+.67*rim));
    if(p.x< -2. && inset>-.25 && abs(seam)<.06){
        float width=(.0018+.004*rim)*smoothstep(-.25,-.05,inset);
        float d=abs(seam+.024*wear+.003*hollow);
        fissure=max(fissure,(1.-smoothstep(.18*width,width+pixel,d))*min(1.,width/pixel));
    }
    float dampHeight=p.y-.014*hollow-.023*wear-.009*fissure;
    float wet=1.-smoothstep(.001,.014,dampHeight);
    wet=max(wet,1.-smoothstep(-.001,.003,p.y));
    float3 c=float3(.866,.829,.79)+(g.color.rgb-roadMean)*.91;
    c+=float3(.23,.17,.09)*dust+.129*wear;
    // Two 15 cm edge lines. Filter across the paint, not along it, so a
    // long grazing view into the bend still has a continuous narrow line.
    float dist=abs(abs(lateral)-3.22);
    float aa=max(.0003,.55*fwidth(lateral));
    float width=.075+.009*wear+.004*(g.color.a-.5);
    float stripe=saturate((width+aa-dist)/(2.*aa))-saturate((aa-width-dist)/(2.*aa));
    if(stripe>0.){
        float scuff=noise(p.xz*float2(12.,3.1));
        float edge=smoothstep(.046,.079,dist);
        float loss=.71*hollow-.69*wear+.56*(scuff-.5)+.17*dust+.11*edge;
        float paint=1.-smoothstep(.115,.345,loss);
        float3 chalk=float3(1.005,1.005,.982)+.137*dust+.095*wear+.33*(g.color.rgb-roadMean);
        c=mix(c,chalk,paint*stripe);
    }
    c*=mix(float3(1.),float3(.724,.71,.682),wet);
    float shoulder=saturate(length(float2(dfdx(fissure),dfdy(fissure))));
    c*=1.-.65*fissure+.12*shoulder*(1.-fissure);
    // Beyond the puddles soften the dry shoulders under the overhanging
    // grasses, even where the small moving shadow map no longer reaches.
    float border=max(0.,4.4-abs(lateral));
    float verge=smoothstep(9.,16.,abs(p.z))*exp(-border*1.65);
    c*=1.-.28*exp(-border*13.)-verge*(.092+.07*dust);
    float3 face=grainNormal(n,g,.51-.24*wet);
    c*=mix(1.,g.detail.a,.55)*(.79+.32*saturate(dot(face,light)));
    float film=wet*smoothstep(-.002,.001,p.y)*(1.-fissure);
    film*=.52+.48*smoothstep(-.12,.21,hollow);
    float gloss=1.-g.detail.b;
    float spec=saturate(dot(face,normalize(view+light)));
    c+=float3(.70,.83,.98)*film*(.038+.27*pow(1.-saturate(dot(view,face)),4.));
    c+=pow(spec,34.)*.014+pow(spec,144.)*film*(.12+.54*gloss);
    float sparkle=smoothstep(.34,.49,gloss)*pow(spec,76.);
    c+=float3(1.,.96,.85)*sparkle*(1.-smoothstep(.001,.004,pixel))*.54;
    return c;
}
