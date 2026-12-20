// 朝の浅瀬. RGB is scene-referred daylight in display-like units. Alpha
// carries physical height (metres) through the opaque multisample resolve.
struct Surface {
    float4 clip [[position]];
    float3 world,normal,tint,local;
    float2 uv;
    float kind [[flat]];
};
struct Screen {
    float4 clip [[position]];
    float2 uv;
};
vertex Screen fullScreen(uint id [[vertex_id]]) {
    float2 p=float2((id<<1)&2,id&2);
    return {float4(p*float2(2,-2)+float2(-1,1),1,1),p};
}
float3 ray(float2 uv,constant AquaFrame& f) {
    float2 p=(uv-.5)*float2(2,-2)*f.upTan.w;
    return normalize(f.forward.xyz+f.rightAspect.xyz*p.x*f.rightAspect.w+f.upTan.xyz*p.y);
}
float4 project(float3 p,constant AquaFrame& f) {
    float3 d=p-f.eyeTime.xyz;
    float z=dot(d,f.forward.xyz);
    return float4(dot(d,f.rightAspect.xyz)/(f.rightAspect.w*f.upTan.w),
                  dot(d,f.upTan.xyz)/f.upTan.w,z*1.00008-.015,z);
}
// Shear sun space so the shadow map's horizontal axes stay aligned with
// the pavement. High posts cast into the same map as the tiny swimmer.
float3 shadowPosition(float3 p,constant AquaFrame& f) {
    float2 xz=p.xz-p.y*f.light.xz/f.light.y;
    return float3((xz-f.lightRight.xz)/f.lightRight.w,0.94-p.y*.091);
}
Surface deform(AquaVertex a,constant AquaPose *poses,constant AquaFrame& f){
    float3 p=a.position,n=a.normal;
    float3 local=p;
    if(a.animal>=0.){
        AquaPose pose=poses[uint(a.animal)];
        float3 along=pose.attitude.xyz;
        float3 up=float3(0,1,0);
        float t=pose.breathing.x;
        if(pose.breathing.w>0.5){
            up=pose.pelvic.xyz;
            if(a.material==8.) {
                float phase=t+p.x*320.+sign(p.z)*1.5;
                p.x+=.003*sin(phase);
                p.y+=.0018*max(0.,cos(phase));
            }
        } else {
            // A travelling wave beginning at the front lobes. The return
            // stroke folds each trailing edge in towards the body.
            float u=saturate((.125-p.x)*3.3);
            float phase=t-7.8*u+0.36*sign(p.z);
            float lift=sin(phase)+.22*sin(2.*phase);
            float flap=a.motion*(.014+.029*pose.breathing.y);
            p.y+=flap*lift;
            p.z*=1.-a.motion*.12*max(0.,cos(phase));
            n.z-=sign(p.z)*a.motion*.46*lift;
            p.z+=u*u*(.014*sin(t*.68-3.*u)+.105*pose.attitude.w);
            p.y+=.002*sin(t-4.*u);
            if(p.x>.135)p.z+=sign(p.z)*.003*sin(0.76*t)*smoothstep(.135,.175,p.x);
        }
        float3 side=normalize(cross(along,up));
        up=cross(side,along);
        float3x3 basis=float3x3(cross(up,side),up,side);
        p=pose.center.xyz+basis*p*pose.center.w;
        n=basis*n;
    } else if(a.material==3.){
        p.xz+=float2(.003,.002)*sin(f.eyeTime.w*2.3+dot(p.xz,float2(5,3)))*p.y;
    }
    float kind=a.material;
    if(kind>=17. && kind<=20.){
        bool previous=f.focus.w>.5;
        // Collapse the inactive fitting set to zero-area triangles here,
        // so the shadow, water reflection and camera always agree.
        if((previous?1.:-1.)*a.jawGill.x>0.)p=float3(0,0,0);
        if(previous)kind-=5.;
    }
    if(kind==15. || kind==17. || kind==20.)local.x=a.motion;
    return {float4(0),p,n,float3(a.tint),local,float2(a.uv),kind};
}
vertex float4 sunVertex(uint id [[vertex_id]],device const AquaVertex* mesh [[buffer(0)]],
                        constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]]) {
    AquaVertex a=mesh[id];
    Surface v=deform(a,poses,f);
    if(a.material==7.) {
        AquaPose pose=poses[uint(a.animal)];
        float3 lateral=normalize(cross(pose.attitude.xyz,float3(0,1,0)));
        v.world-=lateral*float(a.position.z)*a.motion*.47*pose.center.w;
    }
    return float4(shadowPosition(v.world,f),1.);
}
vertex Surface mirrorVertex(uint id [[vertex_id]],device const AquaVertex* mesh [[buffer(0)]],
                           constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]]) {
    Surface o=deform(mesh[id],poses,f);
    o.clip=project(o.world*float3(1,-1,1),f);
    return o;
}
vertex Surface worldVertex(uint id [[vertex_id]],device const AquaVertex* mesh [[buffer(0)]],
                           constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]]) {
    Surface o=deform(mesh[id],poses,f);
    float3 p=o.world;
    // Apparent depth of the submerged geometry at a flat air-water interface.
    float mu=abs(normalize(f.eyeTime.xyz-p).y);
    p.y*=p.y<0.?mu*rsqrt(.7778+mu*mu):1.;
    o.clip=project(p,f);
    return o;
}

float3 random3(float2 cell) {
    uint2 p=as_type<uint2>(int2(cell));
    uint n=p.x*1597334677u+p.y*3812015801u;
    n=(n^(n>>16))*0x7feb352du;
    n=(n^(n>>15))*0x846ca68bu;
    n^=n>>16;
    return float3(n&1023u,(n>>10)&1023u,n>>20)*float3(1./1024.,1./1024.,1./4096.);
}
float noise(float2 p) {
    float2 c=floor(p),a=fract(p);
    a=a*a*(3.-2.*a);
    return mix(mix(random3(c).x,random3(c+float2(1,0)).x,a.x),
               mix(random3(c+float2(0,1)).x,random3(c+1.).x,a.x),a.y);
}
float fbm(float2 p) {
    return .56*noise(p)+.27*noise(float2(p.y,-p.x)*2.13+7.1)+.17*noise(p*4.57);
}
fragment float4 sky(Screen in [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                    texture2d<half> a [[texture(2)]],texture2d<half> b [[texture(3)]]) {
    return float4(skyLight(ray(in.uv,f),f,a,b),1.);
}
float shade(float3 p,depth2d<float> map,constant AquaFrame& f){
    float3 q=shadowPosition(p,f);
    float2 uv=q.xy*float2(.5,-.5)+.5;
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float texel=1./float(map.get_width());
    // Keep contact shadows tight at the waterline. A cable several metres
    // overhead only covers a fraction of the sun and leaves a soft shadow.
    constexpr sampler nearest(coord::normalized,address::clamp_to_edge,filter::nearest);
    float separation=max(0.,q.z-map.sample(nearest,uv))/.091;
    float high=smoothstep(1.8,5.0,separation);
    float sum=0.;
    float r=1.1*texel;
    for(int j=-1;j<=1;++j)
        for(int i=-1;i<=1;++i)
            sum+=map.sample_compare(s,uv+float2(i,j)*r,q.z-.00022);
    float shadow=1.-sum/9.;
    if(shadow>0. && high>0.){
        float spread=.0035*separation/f.lightRight.w;
        float penumbra=0.;
        for(int i=-3;i<=3;i++){
            float2 offset=float2(float(i)*.35,sin(2.4*float(i))*.52);
            penumbra+=map.sample_compare(s,uv+spread*offset,q.z-.00022);
        }
        shadow=mix(shadow,.74*(1.-penumbra/7.),high);
    }
    return shadow*(1.-smoothstep(mix(.90,.58,high),.996,max(abs(q.x),abs(q.y))));
}

// Independent stone sizes, pigmentation and edge wear. Fade out subpixel
// detail in world space to keep the surface quiet when looking down the path.
float chips(float2 p,float footprint) {
    float2 c=floor(p);
    float3 k=random3(c);
    float2 r=fract(p)-.5-(k.xy-.5)*.37;
    r.y+=r.x*(k.y-.5);
    float d=length(r*float2(1.,1.34))+.07*(noise(4.*p)-.5);
    float radius=.069+.226*k.y;
    float body=1.-smoothstep(radius-footprint,radius+footprint,d);
    return body*((k.z-.58)*.49+0.066*sign(r.x+r.y));
}
float crack(float2 xz,float footprint) {
    float2 p=xz+float2(.083,.044)*(fbm(xz*5.)-.5)+.006*(noise(xz*83.)-.5);
    p=float2(.77*p.x-.64*p.y,.64*p.x+.77*p.y)*.91;
    float2 c=floor(p);
    float first=9.,second=9.;
    for(int j=-1;j<=1;++j)for(int i=-1;i<=1;++i){
        float2 cell=c+float2(i,j);
        float2 r=cell+.13+random3(cell).xy*.74-p;
        float d=dot(r,r);
        second=min(second,max(first,d));
        first=min(first,d);
    }
    float d=(sqrt(second)-sqrt(first))*.55;
    float w=.0004+.0027*noise(xz*13.);
    return (1.-smoothstep(w*.25,w+footprint,d))*smoothstep(.29,.58,fbm(xz*1.7))*min(1.,w/footprint);
}
float3 concrete(float3 p,float pixel) {
    float2 uv=p.xz;
    float dust=fbm(uv*1.37)*.17+fbm(uv*21.)*.14+noise(uv*220.)*.09;
    float2 q=float2(uv.x*.866-uv.y*.5,uv.y*.866+uv.x*.5);
    float grain=chips(q*76.,max(.016,pixel*52.))*(1.-smoothstep(.004,.014,pixel));
    grain+=chips(uv*159.,max(.025,pixel*101.))*(1.-smoothstep(.002,.007,pixel))*.76;
    grain+=(noise(q*630.)-.5)*.14*(1.-smoothstep(.001,.005,pixel));
    float3 c=float3(.665,.625,.584)+dust+grain;
    c+=.075*(noise(uv*94.)-.5)+.041*(noise(uv*405.)-.5);
    c+=float3(.14,.07,-.054)*(fbm(q*9.)-.5);
    float wet=1.-smoothstep(-.001,.012,p.y+.004*(noise(uv*190.)-.5));
    c*=mix(float3(1.),float3(.728,.71,.668),wet);
    c*=1.-.61*crack(uv+float2(4.37,1.4),pixel);
    c*=1.-.28*exp(-max(0.,4.4-abs(p.x))*13.);
    return c;
}
// The road carries the interpolated distance inside the break and
// the missing thickness. Chips belong to the exposed section, not to
// a stain painted onto the original pavement.
float3 fracture(float3 p,float2 cut,float pixel,float diffuse) {
    float2 q=p.xz+float2(.37,-.62)*p.y;
    float pockets=fbm(q*12.);
    float2 grit=float2(.8*q.x+.6*q.y,.8*q.y-.6*q.x);
    float face=chips(grit*58.,max(.02,pixel*38.))*(1.-smoothstep(.006,.016,pixel));
    float fine=(noise(q*403.)-.5)*(1.-smoothstep(.001,.005,pixel));
    float3 aggregate=float3(.285,.273,.247)+face*1.18+.15*fine+.19*(pockets-.5);
    float3 sand=mix(float3(.421,.317,.218),float3(.673,.549,.387),
                    smoothstep(.28,.72,fbm(p.xz*4.8)+.42*(pockets-.5)));
    sand+=.17*(noise(grit*122.)-.5)+.16*fine+.22*face;
    sand+=chips(q*202.,max(.025,pixel*113.))*.68*(1.-smoothstep(.003,.008,pixel));
    float scatter=(pockets-.5)*.098+(noise(q*98.)-.5)*.023;
    float apron=smoothstep(.035,.145,cut.x+scatter);
    float3 bed=mix(aggregate,sand,apron);
    bed*=.64+.56*diffuse;
    // Fine sediment collects in shadow at the foot of the broken face.
    bed*=.78+.22*smoothstep(.074,.225,cut.x+scatter);
    return bed;
}
// Bright folds form where refracted rays converge. Superpose curvature
// from independent wave directions, letting small ripples break up the folds.
float caustic(float2 p,float t,float pixel){
    float2 q=p+.017*float2(noise(17.*p+.52*t),noise(p*23.-.61*t));
    float4 phase=float4(dot(q,float2(38.,9.)),dot(q,float2(14.,-44.)),
                        dot(q,float2(79.,57.)),dot(q,float2(31.,134.)));
    float4 k=cos(phase-t*float4(6.6,7.2,10.1,14.));
    float xx=dot(k,float4(.51,.07,.68,.06));
    float xy=dot(k,float4(.11,-.21,.41,.21));
    float yy=dot(k,float4(.04,.82,.31,.77));
    float area=abs((1.+xx)*(1.+yy)-xy*xy);
    float fold=1.-smoothstep(0.,.24+pixel*16.,area);
    return (fold*fold*.176-.019)*(.24+noise(p*3.+.14*t))*(1.-smoothstep(.002,.009,pixel));
}
// Enamel identification tags. Small bitmap numerals are procedural so
// that the nearest post is readable without an atlas or a system font.
float stencil(float2 uv,int digit){
    constexpr ushort glyph[]={0x7b6f,0x749a,0x73e7,0x79e7,0x49ed,0x79cf,0x7bcf,0x4927,0x7bef,0x79ef};
    int2 cell=int2(floor(uv*float2(4,6)));
    if(any(cell<0)||cell.x>=3||cell.y>=5)return 0.;
    return float((glyph[digit]>>(cell.x+cell.y*3))&1);
}
float3 poleTag(float2 uv,float3 enamel,int number){
    bool pale=number<0;
    number=abs(number)%10;
    float2 edge=min(uv,1.-uv);
    float mark=1.-step(.009,abs(min(edge.x,edge.y*1.4)-.039));
    mark=max(mark,1.-step(.009,abs(uv.y-.684)));
    mark=max(mark,1.-step(.009,abs(uv.y-.25)));
    float2 q=float2((uv.x-.133)*3.8,(.6-uv.y)*2.9);
    mark=max(mark,stencil(q,pale?0:1)+stencil(q-float2(1,0),pale?6:7)+stencil(q-float2(2,0),number));
    float2 top=float2((uv.x-.236)*5.,(.91-uv.y)*4.8);
    mark=max(mark,stencil(top,pale?2:0)+stencil(top-float2(1,0),pale?1:3)+stencil(top-float2(2,0),2));
    if(abs(uv.y-.15)<.038 && abs(uv.x-.5)<.255)mark=step(.38,fract(uv.x*22.));
    return mix(enamel,pale?float3(.052,.11,.135):float3(.975,.962,.914),saturate(mark));
}

// Feather the outer 6% into the opposite border before differentiating.
// The generated image is diffuse colour, not a measured displacement scan.
float3 cementTile(texture2d<float> src,float2 uv,float lod){
    constexpr sampler tap(address::clamp_to_edge,filter::linear,mip_filter::linear);
    float2 q=fract(uv)*.94;
    float2 w=1.-smoothstep(0.,.06,q);
    float3 a=src.sample(tap,q,level(lod)).rgb;
    if(w.x>0.)a=mix(a,src.sample(tap,q+float2(.94,0),level(lod)).rgb,w.x);
    if(w.y>0.){
        float3 b=src.sample(tap,q+float2(0,.94),level(lod)).rgb;
        if(w.x>0.)b=mix(b,src.sample(tap,q+.94,level(lod)).rgb,w.x);
        a=mix(a,b,w.y);
    }
    return a;
}
float cementLuma(float3 c){ return dot(c,float3(.23,.68,.09)); }

kernel void bakeConcrete(texture2d<float> src [[texture(0)]],
                         texture2d<float,access::write> color [[texture(1)]],
                         texture2d<float,access::write> detail [[texture(2)]],
                         uint2 id [[thread_position_in_grid]]){
    uint2 size=uint2(color.get_width(),color.get_height());
    if(any(id>=size))return;
    float2 texel=1./float2(size), uv=(float2(id)+.5)*texel;
    float3 base=cementTile(src,uv,0.);
    float l=cementLuma(base), local=cementLuma(cementTile(src,uv,3.));
    float relief=l-local;
    float pore=smoothstep(.035,.22,-relief);
    float2 slope;
    for(int i=0;i<2;i++){
        float2 d=i==0?float2(texel.x,0):float2(0,texel.y);
        float fine=cementLuma(cementTile(src,uv+d,0.)-cementTile(src,uv-d,0.));
        float broad=cementLuma(cementTile(src,uv+d*3.,1.5)-cementTile(src,uv-d*3.,1.5));
        slope[i]=fine*1.35+broad*1.7;
    }
    float rough=clamp(.77-.86*relief+.14*pore,.48,.99);
    color.write(float4(base,.5+relief*2.),id);
    detail.write(float4(.5+slope*.5,rough,1.-.48*pore),id);
}

float3 poleSurface(Surface v,float3 n,float3 view,float3 light,
                   texture2d<float> color,texture2d<float> detail){
    constexpr sampler tile(address::repeat,filter::linear,mip_filter::linear,max_anisotropy(4));
    float y=v.world.y;
    // One wrap per turn. Integrate 1/circumference along the taper
    // (radius = .188 - y/150) to preserve the aspect of individual pores.
    float h=-150./(2.*M_PI_F)*log(1.-y/(.188*150.));
    float2 uv=float2(v.uv.x+.163*h,-h);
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
    float wash=fbm(q*23.+float2(.34,-.8)*y);
    float grain=noise(q*115.+y*.73);
    c*=.72+.28*smoothstep(.25,1.15,y+.35*(wash-.5));
    float d=10.;
    constexpr float bands[]={.72,1.61,2.32,3.73,4.76};
    for(float band : bands){
        if(abs(y-band)<abs(d))d=y-band;
    }
    float runoff=step(d,0.)*exp(-abs(d)*mix(16.,4.,wash))*smoothstep(.34,.81,.56*wash+.44*grain);
    c*=1.-.25*exp(-max(0.,abs(d)-.013)*68.);
    c*=1.-float3(.12,.24,.33)*runoff*(1.35-.7*albedo.a);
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

// Project in metres, so a spangle has the same size on the crossarm,
// hoops and fasteners. Blend the projections around each curved edge.
float3 zincSample(texture2d<float> zinc,float3 p,float3 n){
    constexpr sampler tile(address::repeat,filter::linear,mip_filter::linear,max_anisotropy(4));
    float3 w=n*n;
    w*=w;
    w/=w.x+w.y+w.z;
    float3 q=p/.365;
    return zinc.sample(tile,q.zy).rgb*w.x+zinc.sample(tile,q.xz).rgb*w.y
          +zinc.sample(tile,q.xy).rgb*w.z;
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
    if(v.kind==18.){
        return v.tint*(.56+.42*sun+.13*n.y)+ambient*(.026+.084*rim)+.095*pow(shine,32.);
    }
    if(v.kind==19.){
        return v.tint*(.62+.18*n.y+.43*sun)+ambient*(.067+.23*rim)+.6*pow(shine,92.);
    }
    float3 grain=zincSample(zinc,p,n);
    float facet=cementLuma(grain)-.685;
    if(v.kind==20.){
        // The sign sheet contains both faces. Keep the heavily minified
        // edge samples inside each half to avoid feeding blue into ivory.
        constexpr sampler ink(address::clamp_to_edge,filter::linear,mip_filter::linear,max_anisotropy(4));
        float2 uv=float2(v.uv.x,1.-v.uv.y);
        float2 margin=min(.22,max(.002,fwidth(uv)*.65));
        float2 print=clamp(uv,margin,1.-margin);
        print.x=.5*(print.x+float(v.local.x<0.));
        float3 paint=plates.sample(ink,print).rgb;
        float2 screw=abs(uv-.5)-float2(.4135,.4325);
        float occlusion=(uv.x-.5)*(uv.y-.5)<0.?1.-.46*exp(-dot(screw,screw)*680.):1.;
        float edge=min(min(uv.x,1.-uv.x),min(uv.y,1.-uv.y));
        float roll=1.-smoothstep(0.,.014,edge);
        float3 color=paint*(.704+.36*sun+.047*uv.x-.053*uv.y);
        color+=ambient*(.066+.18*rim)+.19*pow(shine,66.);
        return (color+roll*(.074+facet))*occlusion;
    }
    // Dull zinc facets scatter the sky in the shade. Painted transformer
    // panels retain a smoother finish than the exposed fastening hardware.
    float exposed=1.-v.local.x;
    float dark=smoothstep(.27,.55,v.tint.g);
    float rough=clamp(.51-facet*1.6,.3,.78);
    float3 metal=v.tint+(grain-float3(.668,.686,.704))*mix(.19,1.12,exposed)*(.55+.45*dark);
    float3 c=metal*(.56+.21*n.y+.48*sun-.076*n.z);
    c+=ambient*(.11+.28*rim+.145*exposed*dark)*(1.12-rough);
    c+=pow(shine,mix(94.,18.,rough))*.36;
    if(exposed<.5){
        float y=v.uv.y;
        float recess=1.-smoothstep(.236,.306,v.uv.x);
        float fins=smoothstep(.43,.55,abs(n.z))*smoothstep(.042,.086,y)*(1.-smoothstep(.68,.72,y));
        float drip=noise(p.xz*112.);
        float lip=exp(-abs(.728-y)*mix(23.,57.,drip));
        c*=1.-.33*recess*fins-.24*lip;
        c*=1.-float3(.04,.11,.18)*lip*drip;
    }
    float rust=smoothstep(.02,.23,grain.r-grain.b);
    c=mix(c,float3(.39,.218,.118),rust*.64*exposed);
    return c;
}

fragment float4 surface(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                        depth2d<float> shadow [[texture(0)]],
                        texture2d<half> dawn [[texture(2)]],texture2d<half> nextSky [[texture(3)]],
                        texture2d<float> poleColor [[texture(4)]],
                        texture2d<float> poleDetail [[texture(5)]],
                        texture2d<float> zinc [[texture(6)]],texture2d<float> plates [[texture(7)]]) {
    float3 p=v.world;
    float3 n=normalize(v.normal);
    float3 view=normalize(f.eyeTime.xyz-p),light=f.light.xyz;
    float3 halfway=normalize(light+view);
    float diffuse=saturate(dot(n,light)),spec=saturate(dot(n,halfway));
    float3 c=v.tint;
    float alpha=p.y;
    float pixel=max(.00006,length(fwidth(p.xz))*.64);
    float shadeAmount=shade(p,shadow,f);
    if(v.kind==0.){
        c=concrete(p,pixel)*(.82+.27*diffuse);
        if(v.uv.x>-.075){
            float worn=v.uv.x+.014*(noise(p.xz*101.)-.5);
            float edge=1.-smoothstep(0.,.057,abs(worn+.014));
            c*=1.-.24*edge;
            float broken=smoothstep(.002,.012,v.uv.y+.38*min(0.,worn));
            c=mix(c,fracture(p,v.uv,pixel,diffuse),broken);
        }
        c+=pow(spec,34.)*.021;
        float sparkle=pow(noise(p.xz*421.),14.)*pow(spec,24.);
        c+=float3(1.18,1.12,.94)*sparkle*(1.-smoothstep(.001,.004,pixel));
    }else if(v.kind<=2.){
        float rough=fbm(p.xz*80.+p.y*47.);
        c*=.67+.5*diffuse+(rough-.5)*.16;
        if(v.kind==2.)c+=pow(spec,56.)*.38;
        else c*=.78+.22*smoothstep(.0,.13,p.y);
    }else if(v.kind==3.){
        c*=.86+.34*diffuse+.28*abs(dot(n,light));
        c+=.18*pow(spec,20.);
        c*=.79+.38*smoothstep(.1,.56,p.y);
        c+=float3(.052,.08,.012)*(1.-diffuse);
    }else if(v.kind==16. && f.focus.z<.5){
        c=poleSurface(v,n,view,light,poleColor,poleDetail);
    }else if(v.kind==11.||v.kind==16.){
        float2 q=float2(p.x+p.z*.57,p.y);
        float2 streak=float2(p.x-p.z*.79,p.y*.089);
        float patina=fbm(streak*21.)-.5;
        float pores=noise(q*210.)-.5;
        c+=.12*patina+.09*(fbm(q*9.)-.5);
        c+=(.15*pores-.19*smoothstep(.31,.47,pores))*(1.-smoothstep(.002,.012,pixel));
        c*=.68+.39*diffuse+.045*n.y;
        c*=.75+.25*smoothstep(.35,1.12,p.y+patina*.29);
    }else if(v.kind>=17. && v.kind<=20.){
        c=hardware(v,n,view,f,dawn,nextSky,zinc,plates);
    }else if(v.kind==12.||v.kind==14.){
        float glaze=float(v.kind==14.);
        float rim=pow(1.-saturate(dot(n,view)),3.);
        c*=.58+.23*n.y+.51*diffuse;
        c+=float3(.72,.835,1.)*(.15*rim+.09*saturate(n.y));
        c+=mix(.265,.57,glaze)*pow(spec,mix(29.,88.,glaze));
    }else if(v.kind==13.){
        c*=.68+.55*diffuse;
        c+=.084*pow(spec,39.)+.04*saturate(n.y);
    }else if(v.kind==15.){
        c=poleTag(v.uv,c,int(round(v.local.x)))*(.78+.29*diffuse);
    }else if(v.kind==10.){
        float2 q=p.xz+float2(.31,.85)*p.y;
        c*=.68+.46*diffuse+.26*(fbm(q*216.)-.5);
        c+=.096*(noise(q*430.)-.5);
        c*=.74+.26*smoothstep(.44,.79,v.uv.y);
    }else if(v.kind==9.){
        c+=.14*exp(-110.*abs(v.uv.x-.5))+.032*sin(72.*v.uv.y-32.*abs(v.uv.x-.5));
    }else{
        float2 uv=v.local.xz+float2(.31,.73)*v.local.y;
        float fleck=chips(uv*117.,max(.018,pixel*60.));
        float band=sin(uv.x*306.+fbm(uv*70.)*3.+abs(uv.y)*67.);
        float mottling=fbm(uv*58.)-.5;
        if(v.kind==5.){
            c*=.72+.28*diffuse;
            c+=.74*pow(spec,96.)+.085*pow(1.-saturate(dot(view,n)),3.);
        }else if(v.kind==7.){
            float rim=1.-smoothstep(.01,.082,min(min(v.uv.x,1.-v.uv.x),1.-v.uv.y));
            float ribs=pow(abs(sin(37.*v.uv.x+v.uv.y*.85)),12.);
            c=c*(.68+.42*diffuse)+.15*rim+.069*ribs+mottling*.25;
            alpha=.38+.38*rim+.1*ribs+.22*(1.-v.uv.y);
        }else{
            c+=(v.kind==4.?1.:.45)*(fleck+.62*mottling+.071*band+.17*(noise(uv*510.)-.5));
            c*=.69+.47*diffuse;
            c+=.19*pow(spec,32.)+.083*pow(1.-abs(dot(view,n)),2.);
        }
    }
    if(p.y<0.)c+=caustic(p.xz,f.eyeTime.w,pixel)*smoothstep(.004,.064,-p.y);
    c*=mix(float3(1.),float3(.51,.575,.665),shadeAmount*(v.kind==0.?0.72:v.kind==3.?.43:.65));
    c=mix(c,float3(.81,.88,.955),smoothstep(6.,48.,length(f.eyeTime.xyz-p))*.91);
    return float4(c,alpha);
}

float2 ring(float2 p,float age){
    float d=length(p);
    float x=d-age*.44;
    float envelope=smoothstep(0.,.12,age)*(1.-smoothstep(.42,1.7,age));
    return (p/max(.001,d))*.069*envelope*exp(-144.*x*x)*sin(136.*x);
}
float2 slope(float2 p,constant AquaFrame& f){
    float t=f.eyeTime.w;
    float2 d=float2(.007,.002)*sin(dot(p,float2(38.,9.))-t*6.6)
            +float2(.004,-.012)*sin(dot(p,float2(14.,-44.))-t*7.2)
            +float2(.006,.004)*sin(dot(p,float2(79.,57.))-t*10.1)
            +float2(.001,.005)*sin(dot(p,float2(31.,134.))-t*14.);
    d*=.22+.96*noise(p*1.6+t*.26);
    d+=ring(p-f.lightUp.xy,t-f.lightUp.z)*f.lightUp.w;
    d+=ring(p-float2(-3.47,.47),fmod(t+.49,7.72));
    d+=ring(p-float2(1.2,2.3),fmod(t+3.,9.1));
    return d;
}
// xy is surface slope. Its changing curvature also concentrates or
// disperses sunlight on the road, visible when looking straight down.
float3 footWave(float2 r,float d,float radius,float peak,float k) {
    float x=(d-radius)*k;
    if(abs(x)>11.)return float3(0.);
    float a=peak*exp(-.042*x*x)*smoothstep(0.,.075,d);
    return a*float3(r/max(d,.001)*sin(x),cos(x));
}
fragment float4 water(Screen in [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                      constant AquaWaves& steps [[buffer(2)]],
                      texture2d<float> world [[texture(0)]],texture2d<float> mirror [[texture(1)]],
                      texture2d<half> a [[texture(2)]],texture2d<half> b [[texture(3)]]) {
    constexpr sampler samp(filter::linear,address::clamp_to_edge);
    float4 scene=world.sample(samp,in.uv);
    float3 c=scene.rgb;
    float3 dir=ray(in.uv,f);
    if(scene.a<0. && dir.y<-.001) {
        float distance=-f.eyeTime.y/dir.y;
        float2 p=f.eyeTime.xz+distance*dir.xz;
        float3 wake=0.;
        if(steps.ring.x>0.) {
            float2 jitter=float2(noise(p*4.),noise(p*6.+2.))-.5;
            float2 q=p+.026*jitter+.005*(noise(p*19.)-.5);
            for(uint i=0;i<uint(steps.ring.x);i++) {
                float4 contact=steps.splashes[i], bow=steps.trains[i];
                float2 r=q-contact.xy, b=q-bow.xy;
                float d=length(r);
                wake+=footWave(r,d,contact.z,contact.w,84.);
                // Only the water carried ahead by the toe forms a fast crest.
                float front=smoothstep(.03,.56,d-contact.z);
                wake+=footWave(b,length(b),bow.z,bow.w*front,57.);
            }
            wake.z*=.68+.46*jitter.x+.26*jitter.y;
        }
        float2 grad=slope(p,f)+wake.xy;
        float3 normal=normalize(float3(grad.x,1.,grad.y));
        float3 reflected=reflect(dir,normal);
        float2 scale=float2(1./f.rightAspect.w,-1.)*(.5/f.upTan.w);
        float3 virtualRay=reflected*float3(1,-1,1);
        float2 offset=float2(dot(virtualRay,f.rightAspect.xyz),dot(virtualRay,f.upTan.xyz));
        float2 uv=.5+offset*scale/max(.1,dot(virtualRay,f.forward.xyz));
        float4 mirrored=mirror.sample(samp,uv);
        float3 sky=skyLight(reflected,f,a,b);
        float3 env=mix(sky,mirrored.rgb,smoothstep(-8.7,-.1,mirrored.a));
        float2 bend=float2(dot(grad,f.rightAspect.xz),dot(grad,f.upTan.xz));
        float4 below=world.sample(samp,in.uv+bend*scale*scene.a/max(distance,.14)*.57);
        float3 bottom=below.a<0.?below.rgb:c;
        bottom*=1.+clamp(wake.z,-.22,.30)*smoothstep(0.,.045,-scene.a);
        float fresnel=pow(1.-saturate(-dot(dir,normal)),4.);
        float coverage=smoothstep(.0,.0015,-scene.a);
        float depth=max(0.,-scene.a-.10);
        float3 attenuated=bottom*exp(-float3(1.42,.53,.30)*depth);
        float3 submerged=mix(attenuated,float3(.49,.625,.65),saturate(-scene.a*.88));
        float3 color=mix(submerged,env,.086+.73*fresnel);
        color+=max(env-.94,0.)*(.105+.35*fresnel);
        float d=length(reflected-f.light.xyz);
        float glitter=exp(-d*d*5800.)*1.12+.082*exp(-d*d*202.);
        float2 facet=grad+.081*(float2(noise(p*181.),noise(p*213.+4.))-.5);
        float sparkle=length(reflect(dir,normalize(float3(facet.x,1.,facet.y)))-f.light.xyz);
        glitter+=1.15*exp(-sparkle*sparkle*1480.);
        color+=float3(1.,.96,.89)*glitter;
        c=mix(c,color,coverage);
    }
    float2 uv=in.uv-.5;
    c*=1.025-.15*dot(uv,uv);
    c=mix(float3(dot(c,float3(.22,.7,.08))),c,1.09);
    return float4(saturate(c),1.);
}
