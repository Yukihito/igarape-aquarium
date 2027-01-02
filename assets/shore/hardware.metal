float3 poleSurface(Surface v,float3 n,float3 view,float3 light,
                   texture2d<float> color,texture2d<float> detail){
    constexpr sampler tile(address::repeat,filter::linear,mip_filter::linear,max_anisotropy(4));
    float y=v.local.y;
    // One wrap per turn. Integrate 1/circumference along the taper
    // (radius = .188 - y/150) to preserve the aspect of individual pores.
    float h=-150./(2.*M_PI_F)*log(1.-y/(.188*150.));
    float2 offset=v.uv.y*float2(1.,.73);
    float2 uv=float2(v.uv.x+.163*h,-h)+offset;
    float4 albedo=color.sample(tile,uv);
    float4 grit=detail.sample(tile,uv);
    float2 slope=grit.rg*2.-1.;
    float3 up=float3(0,1,0), tangent=cross(up,n);
    float3 normal=normalize(n-tangent*slope.x+up*(slope.y-.163*slope.x));
    // Neutralise the warm cast of the source while retaining its mineral flecks.
    float3 c=v.tint+(albedo.rgb-float3(.688,.656,.619))*1.18;
    float diffuse=saturate(dot(light,normal));
    float rim=pow(1.-saturate(dot(view,normal)),3.);
    float shine=pow(saturate(dot(normal,normalize(light+view))),mix(65.,9.,grit.b));
    float sky=.649+.245*normal.y-.095*normal.z+.048*normal.x;
    c*=grit.a*(sky+.415*diffuse);
    c+=float3(.78,.88,1.)*(rim*.16+shine*.24)*(1.-grit.b);
    // Damp footing and narrow trails of runoff starting under the actual straps.
    float2 q=n.xz*.175;
    float wash=fbm(q*23.+float2(.34,-.8)*y+offset*11.);
    float grain=noise(q*115.+y*.73+offset*37.);
    c*=.72+.28*smoothstep(.25,1.15,y+.35*(wash-.5));
    float d=10.;
    constexpr float bands[]={.72,1.61,2.32,3.73,4.76};
    for(float band : bands){
        if(abs(y-band)<abs(d))d=y-band;
    }
    float runoff=step(d,0.)*exp(-abs(d)*mix(16.,4.,wash))*smoothstep(.34,.81,.56*wash+.44*grain);
    c*=1.-.25*exp(-max(0.,abs(d)-.013)*68.);
    c*=1.-float3(.12,.24,.33)*runoff*(1.35-.7*albedo.a);
    // Alternating step bolts in poles::lower_hardware, 31 mm washer,
    // 13 mm shank. Integrate the nearby obstruction of the bright sky
    // even on the shaded side, where a direct sun shadow is invisible.
    float row=clamp(floor((y-2.03)/.415+.5),0.,14.);
    float dy=y-(2.03+.415*row);
    float side=1.-2.*(row-2.*floor(row*.5));
    float r=.188-y/150.;
    float2 delta=float2(n.x*r,dy);
    float gap=max(0.,length(delta)-.030);
    float facing=smoothstep(.48,.84,n.z*side);
    float soft=exp(-gap*37.);
    float reach=length(delta*float2(1.,.72)+float2(-.009,.021));
    // The shaft above the receiver cuts a longer, softer wedge from
    // the upper hemisphere. Keep the washer contact tight against it.
    float below=max(0.,-dy);
    float width=.018+.48*below;
    float shank=exp(-abs(delta.x)/width-11.*below)*smoothstep(.012,.045,-dy);
    float skyLoss=.47*soft+.24*exp(-reach*18.)+.41*shank;
    c*=1.-facing*skyLoss;
    // The plates sit a few centimetres off the shaft, blocking a
    // soft patch of skylight even on the side facing away from the sun.
    if(n.x>0. && y<2.55){
        float z=abs(q.y);
        float2 lower=float2(z,abs(y-1.59))-float2(.068,.093);
        float2 upper=float2(z,abs(y-2.30))-float2(.081,.115);
        float gap=min(length(max(lower,0.)),length(max(upper,0.)));
        c*=.8+.2*smoothstep(0.,.071,gap);
    }
    return c;
}

// Reuse the lettering in the two enamel textures for the last digit on
// both plates. Glyph bounds are in pixels on the 1484 x 1060 sheet.
// The original 174 / 064 pair needs no overprint.
float3 numberPlate(float3 base,float2 uv,float id,texture2d<float> plates){
    int digit=clamp(int(round(abs(id))),1,7);
    if(digit==4)return base;
    constexpr float4 glyphs[]={
        {122,418,111,453}, {431,220,82,126}, {334,220,81,127},
        {461,418,184,453}, {1039,416,166,462}, {1039,416,166,462}, {283,418,172,453}
    };
    float4 box=glyphs[digit-1];
    float2 q=(uv-float2(id<0.?.773:.745,.609))/float2(.222,.43)+.5;
    float2 footprint=fwidth(q);
    // Keep the top and bottom rules clear of the replacement.
    float2 delta=abs(q-.5);
    float mask=(1.-smoothstep(.51,.56,delta.x))*(1.-smoothstep(.50,.54,delta.y));
    constexpr sampler ink(address::clamp_to_edge,filter::linear,mip_filter::linear);
    float2 at=(box.xy+q*box.zw)/float2(1484,1060);
    float value=plates.sample(ink,at).g;
    float mark=saturate(((digit==5||digit==6?1.-value:value)-.15)*1.32);
    // Form the missing five from the lower bowl of six. Open the bowl
    // on the left and replace the upper loop with a stem and cap.
    if(digit==5){
        float2 d=max(footprint*.5,.001);
        float2 bar=1.-smoothstep(float2(.5,.075)-d,float2(.5,.075)+d,abs(q-float2(.5,.075)));
        float stem=1.-smoothstep(.18-d.x,.18+d.x,abs(q.x-.18));
        mark=mix(max(bar.x*bar.y,stem*smoothstep(-d.y,d.y,q.y)),mark,smoothstep(.29,.35,q.y));
        float opening=1.-smoothstep(.105-d.y,.105+d.y,abs(q.y-.61));
        mark*=1.-opening*(1.-smoothstep(.44-d.x,.44+d.x,q.x));
    }
    float3 dark=float3(.065,.13,.19), pale=float3(.927,.895,.817);
    float3 paint=mix(dark,pale,id<0.?1.-mark:mark);
    return mix(base,paint,mask);
}

float3 ironCover(Surface v,float3 n,float3 view,float3 light,float pixel,texture2d<float> zinc){
    float2 q=v.uv;
    float r=length(q);
    float3 grain=zinc.sample(stoneSampler,q/.41).rgb;
    float grit=surfaceLuma(grain)-.685;
    float patina=fbm(q*16.)+.38*grit;
    float rubbed=smoothstep(.0014,.0049,v.local.y+.002*grit);
    // The key slots sit in the two gaps in the tread. A small wave stamp
    // in the central boss is intentionally independent of any real town.
    float aa=clamp(pixel,.0003,.006);
    float slot=length(float2(abs(q.x)-.235,max(0.,abs(q.y)-.005)));
    float key=1.-smoothstep(.006-aa,.006+aa,slot);
    float rim=1.-smoothstep(.006,.009+aa,slot);
    float wave=q.y+.004*sin(q.x*94.);
    float stamp=max(1.-smoothstep(.002-aa,.002+aa,abs(r-.057)),
        (1.-smoothstep(.003-aa,.003+aa,abs(wave-clamp(round(wave/.018),-1.,1.)*.018)))
        *(1.-smoothstep(.043-aa,.043+aa,r)));
    rubbed=max(rubbed,max(stamp,.62*rim));
    float oxide=smoothstep(.39,.75,patina-.76*grit)*(1.-.64*rubbed);
    float3 c=mix(float3(.188,.177,.166),float3(.369,.363,.343),rubbed);
    c+=.83*grit+.18*(patina-.5)+oxide*float3(.124,.043,-.015);
    c*=.61+.62*saturate(dot(n,light));
    float shine=saturate(dot(n,normalize(light+view)));
    float sky=pow(1.-saturate(dot(n,view)),4.);
    c+=float3(.73,.85,1.)*(.044+.17*sky+.31*pow(shine,52.))*(.46+.54*rubbed);
    c*=.44+.56*smoothstep(.0005,.0015,v.local.y);
    return mix(c,float3(.06,.052,.045),key);
}

float3 hardware(Surface v,float3 n,float3 view,constant AquaFrame& f,
                texture2d<half> dawn,texture2d<half> nextSky,
                texture2d<float> zinc,texture2d<float> plates){
    float3 p=v.world, light=f.light.xyz;
    float3 r=reflect(-view,n);
    float rim=pow(1.-saturate(dot(n,view)),4.);
    float sun=saturate(dot(light,n));
    float skyWeight=smoothstep(.02,.48,r.y);
    float3 sky=min(float3(1.4),skyLight(r,f,dawn,nextSky));
    float3 ambient=mix(float3(.26,.265,.22),sky,skyWeight);
    float shine=saturate(dot(normalize(light+view),n));
    if(v.kind==ShoreCable){
        return v.tint*(.56+.42*sun+.13*n.y)+ambient*(.026+.084*rim)+.095*pow(shine,32.);
    }
    if(v.kind==ShorePorcelain){
        // Dust settles on the upward-facing skirts. Keep a little of the
        // porcelain glaze, distinct from the chalked paint beside it.
        float dust=.06+.09*saturate(n.y)+.045*noise(p.xz*21.+p.y*8.);
        return v.tint*(1.-dust)*(.62+.18*n.y+.43*sun)
               +ambient*(.043+.11*rim)+.23*pow(shine,54.);
    }
    float3 grain=stoneFace(p/.365,n,zinc);
    float facet=surfaceLuma(grain)-.685;
    if(v.kind==ShoreEnamel){
        // The sign sheet contains both faces. Keep the heavily minified
        // edge samples inside each half to avoid feeding blue into ivory.
        constexpr sampler ink(address::clamp_to_edge,filter::linear,mip_filter::linear,max_anisotropy(4));
        float2 uv=float2(v.uv.x,1.-v.uv.y);
        float2 margin=min(.22,max(.002,fwidth(uv)*.65));
        float2 print=clamp(uv,margin,1.-margin);
        print.x=.5*(print.x+float(v.local.x<0.));
        float3 paint=numberPlate(plates.sample(ink,print).rgb,uv,v.local.x,plates);
        float2 screw=abs(uv-.5)-float2(.4135,.4325);
        float occlusion=(uv.x-.5)*(uv.y-.5)<0.?1.-.46*exp(-dot(screw,screw)*680.):1.;
        float edge=min(min(uv.x,1.-uv.x),min(uv.y,1.-uv.y));
        float roll=1.-smoothstep(0.,.014,edge);
        float3 color=paint*(.704+.36*sun+.047*uv.x-.053*uv.y);
        color+=ambient*(.066+.18*rim)+.19*pow(shine,66.);
        return (color+roll*(.074+facet))*occlusion;
    }
    // Keep the fittings at eye level intact. A weathered surface picks
    // up broad skylight with only a trace of a distinct cloud reflection.
    bool tank=v.kind==ShoreTransformer;
    float age=tank?1.:smoothstep(3.6,5.25,v.local.y);
    float dark=smoothstep(.27,.55,v.tint.g);
    float oxide=smoothstep(-.095,.08,-facet+.035*(noise(p.xz*9.+p.y*5.)-.5));
    float rough=clamp(.51-facet*1.6,.3,.78);
    rough=mix(rough,.705+.155*oxide,age);
    float3 tint=tank?v.tint:mix(v.tint,v.tint*float3(.995,.976,.95),age);
    float3 metal=tint+(grain-float3(.668,.686,.704))*(tank?.24:1.12-.36*age)*(.55+.45*dark);
    float3 c=metal*(.56+.21*n.y+.48*sun-.076*n.z);
    float3 broad=mix(float3(.28,.275,.24),float3(.65,.705,.75),.52+.43*n.y);
    float3 reflected=mix(ambient,broad,age*.69);
    c+=reflected*(.11+.28*rim+(tank?0.:.145*dark))*(1.12-rough);
    c+=pow(shine,mix(94.,18.,rough))*mix(.36,.068,age);
    if(tank){
        // Radius and height in metres. Shelter the roots of the fins and
        // collect rain stain under the lid, bands and rolled bottom edge.
        float y=v.uv.y;
        float recess=1.-smoothstep(.239,.308,v.uv.x);
        float fins=smoothstep(.042,.086,y)*(1.-smoothstep(.68,.72,y));
        float wet=noise(p.xz*26.+p.y*.84);
        float trickle=noise(p.xz*69.+p.y*1.6);
        float streak=smoothstep(.36,.85,.58*wet+.42*trickle);
        float lip=exp(-abs(.728-y)*mix(27.,12.,wet));
        float strap=min(min(abs(y-.125),abs(y-.39)),abs(y-.65));
        float edge=exp(-abs(.027-y)*45.);
        float deposit=.24*lip+.19*edge+.13*exp(-strap*62.);
        c*=1.-.23*recess*fins-deposit;
        c*=1.-float3(.095,.157,.224)*streak*(.55+2.7*deposit);
    }else{
        float rust=smoothstep(.02,.23,grain.r-grain.b);
        c=mix(c,float3(.39,.218,.118),rust*.64);
    }
    return c;
}
