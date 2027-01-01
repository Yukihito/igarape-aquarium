// The same light path in mm drives backlighting and the shadow on the bed.
// Limit grazing paths through curved tissue at the resolution of the mesh.
float lobePath(float span,float incidence){
    return mix(9.,.56,smoothstep(.04,.63,span))/max(.38,abs(incidence));
}

// Sample all three planes at the same physical scale. Offset the bands
// independently so patterns do not line up at the shoulder.
float3 pigmentLayer(AQUA_IMAGE tile,float3 p,float3 w,float row){
    float3 color=w.x*pigmentSample(tile,p.zy+float2(.31,.23+row))
                +w.y*pigmentSample(tile,p.xz+float2(.51,.50+row))
                +w.z*pigmentSample(tile,p.xy+float2(.51,.67-row));
    return color-float3(.600,.443,.255);
}

// Both the projection and its weights live in the undeformed animal's
// frame. A turn must not move the pigment under the specular highlights.
float3 shellPigment(Surface v,AQUA_IMAGE tile){
    float3 w=float3(v.restNormalId.xyz);
    w*=w;
    w*=w;
    w/=max(1.e-6,w.x+w.y+w.z);
    float row=(float(v.restNormalId.w)-1.)*.21;
    float3 variation=pigmentLayer(tile,v.local/.45,w,row);
    if(v.kind!=ShoreTailBlade && v.kind!=ShoreLobeBlade && v.kind!=ShoreLobeRoot && v.kind!=ShoreTailRoot){
        // A second, finer population of flecks, at a different angle.
        float fine=v.kind==ShoreCuticle ? mix(.60,.41,smoothstep(-.4,.5,v.uv.x)) : .60;
        variation+=fine*pigmentLayer(tile,v.local.zxy/.139,w.zxy,.08-row);
    }
    // Re-centre the amber pigment around the original pale, sandy grey.
    float value=dot(variation,float3(.26,.60,.14));
    return mix(float3(value,value,value),variation,.37)*1.16;
}

// Trace into the undeformed segment. Its lateral axis stays horizontal
// in both the pond and the inspection camera, even on a diving turn.
float3 tissueRay(Surface v,float3 view){
    float3 axis=normalize(float3(v.trunkAxis));
    float3 side=normalize(cross(axis,float3(0,1,0)));
    float3 sight=applyBasis(view,float3x3(axis,cross(side,axis),side));
    float3 normal=normalize(float3(v.restNormalId.xyz));
    return refract(-sight,normal,.88);
}

// Nearest centre of a triangular lattice. The two staggered rows give
// hexagonal facets with a slightly rounded lens inside each cell.
float4 eyeFacet(float2 p){
    float2 period=float2(1.,1.7320508);
    float2 a=p-period*round(p/period);
    float2 b=a-copysign(.5*period,a);
    float2 q=dot(a,a)<dot(b,b)?a:b;
    float2 index=round((p-q)*float2(2.,1.1547));
    index.x-=512.*floor(index.x/512.);
    float3 variation=random3(index)-.5;
    float rim=max(abs(q.x),dot(abs(q),float2(.5,.8660254)));
    float lens=1.-smoothstep(.29,.52,rim);
    return float4(lens-.66,variation.x,.105*q+.058*variation.yz);
}

float3 compoundEye(Surface v,float3 n,float3 sight,float3 light,float3 pigment){
    // The cornea and the folded lip share a continuous mesh. The disk
    // radius measures distance along its surface, about 22 mm to the rim.
    float r=length(v.uv);
    float d=(1.-r)*22.;
    float aa=max(.08,fwidth(d)*.55);
    float diffuse=saturate(dot(n,light));
    float3 skin=(v.tint+pigment)*(.69+.47*diffuse);
    if(float(v.restNormalId.w)<float(AquaSwimWakes)){
        // A diffuse core under the clear cuff, along eyes.rs::stalk.
        float3 p=v.local*1000.;
        float3 dir=tissueRay(v,sight);
        p.z=abs(p.z);
        dir.z*=sign(v.local.z);
        p-=float3(127.,10.,32.);
        float3 axis=normalize(float3(.33,.35,.88));
        p-=axis*dot(axis,p);
        dir-=axis*dot(axis,dir);
        float3 closest=p+dir*clamp(-dot(dir,p)/max(.01,dot(dir,dir)),0.,10.);
        float core=exp2(-dot(closest,closest)*.097);
        skin=mix(skin,float3(.52,.506,.421)*(.85+.28*diffuse),.42);
        skin-=float3(.085,.098,.087)*core;
    }
    skin*=1.-.37*smoothstep(-2.8,0.,d);
    skin+=.058*(1.-smoothstep(.05,.48,abs(d+.64)));
    // Use the rest frame for both footprint and pigment. Average the
    // individual lenses away before they can shimmer in the distance.
    float pitch=.18;
    float footprint=max(length(dfdx(v.local)),length(dfdy(v.local)))*1000.;
    float detail=1.-smoothstep(.27,.82,footprint/pitch);
    // Tangent to the corneal disk in world space. Derivatives are taken
    // before discarding any lanes at the lip or the subpixel limit.
    float2 dx=dfdx(v.uv),dy=dfdy(v.uv);
    float3 t=dfdx(v.world)*dy.y-dfdy(v.world)*dx.y;
    t-=n*dot(n,t);
    t*=rsqrt(max(1.e-24,dot(t,t)))*sign(dx.x*dy.y-dx.y*dy.x);
    if(d < -aa)return skin;
    float4 facet=0.;
    if(detail>0.){
        // Change from a planar cap to 256 columns around the flank.
        // An integral count lets the two sides of the wrap agree.
        float2 plane=v.uv*(22./pitch);
        facet=eyeFacet(plane);
        if(r>.31){
            float2 belt=float2(atan2(v.uv.y,v.uv.x)*(256./6.2831853),d/pitch);
            float4 f=eyeFacet(belt);
            float2 radial=v.uv/r;
            f.zw=f.z*float2(-radial.y,radial.x)-f.w*radial;
            facet=mix(facet,f,smoothstep(.31,.43,r));
        }
        facet*=detail;
    }
    // Screening pigment absorbs light along the axes of the individual
    // lenses. The dark patch follows the observer through the water.
    float facing=saturate(dot(n,sight));
    float pupil=smoothstep(.925,.996,facing);
    float3 pigmentBed=mix(float3(.127,.114,.083),float3(.176,.126,.076),smoothstep(.48,1.,r));
    pigmentBed+=.15*pigment+.031*(noise(v.uv*13.)-.5);
    pigmentBed*=1.-.62*pupil;
    float3 lens=pigmentBed*(.79+.40*diffuse);
    // Cool light from above, warm bounce from the sandy bottom.
    float3 curved=normalize(n+t*facet.z+cross(n,t)*sign(v.local.z)*facet.w);
    float sky=smoothstep(.30,.79,reflect(-sight,curved).y);
    lens+=mix(float3(.030,.021,.012),float3(.046,.077,.102),sky)*(.54+.46*diffuse);
    float spec=saturate(dot(curved,normalize(light+sight)));
    float glint=.085*pow(spec,42.)+.325*pow(spec,420.);
    lens+=glint*(1.+.64*facet.x+.81*facet.y);
    lens+=.082*facet.x+.042*facet.y+.098*pow(1.-facing,3.);
    lens*=.67+.33*smoothstep(0.,1.18,d);
    return mix(skin,lens,smoothstep(-aa,aa,d));
}

// The softly granulated field merges into a smoother, reinforced margin.
// Keep the relief in the rest frame and filter it before taking slopes.
float3 headShield(Surface v,float3 pigment,float3 n,float3 view,float3 light){
    bool dorsal=v.kind==ShoreDorsalPlate;
    float2 q=v.uv;
    float r=length(q);
    float lip=smoothstep(.86,.922,r)*(1.-smoothstep(.954,.995,r));
    float field=1.-smoothstep(.77,.91,r);
    float2 mm=dorsal ? q*float2(17.,19.) : float2(-1000.*v.local.y,31.*q.y);
    float pixel=max(length(dfdx(mm)),length(dfdy(mm)));
    float fine=1.-smoothstep(.10,.32,pixel);
    float resolved=1.-smoothstep(.27,.73,pixel);
    float3 textureNoise=noise3(mm*.72+float(v.restNormalId.w)*7.2);
    float2 uv=mm+.18*textureNoise.xy;
    float grain=noise(uv*2.06)-.5;
    float speckle=.74*(noise(uv*3.54)-.5);
    // Short, interrupted creases that turn with the outer part of the plate.
    float bend=q.x+.37*q.y*q.y+.10*q.y+.022*textureNoise.z;
    float lines=sin(51.*bend+2.*sin(13.*bend+.83*q.y));
    float crease=pow(saturate(lines),5.)*smoothstep(.29,.64,r)
                 *smoothstep(.34,.68,noise(q*4.8+2.));
    // Differentiate each height band before applying its pixel filter.
    float2 height=field*float2(.046*grain-.043*crease,.046*speckle);
    float2 weights=float2(resolved,fine);
    float3 dx=1000.*dfdx(v.world),dy=1000.*dfdy(v.world);
    float3 a=cross(dy,n),b=cross(n,dx);
    float det=dot(dx,a);
    float3 slope=a*dot(dfdx(height),weights)+b*dot(dfdy(height),weights);
    slope*=sign(det)/max(abs(det),1.e-6);
    n=normalize(n-slope);
    float3 color=v.tint+pigment*.90;
    color+=field*(.091*dot(float2(grain,speckle),weights)-.051*crease*resolved-float3(.014,.029,.038));
    color+=lip*float3(.074,.061,.038)*(.58+.67*textureNoise.z);
    color*=1.-.12*smoothstep(.70,.86,r)*(1.-lip);
    color*=.69+.47*saturate(dot(n,light));
    float spec=saturate(dot(n,normalize(view+light)));
    color+=(.15+.17*lip)*pow(spec,34.+45.*lip);
    color+=.064*pow(1.-saturate(dot(n,view)),2.);
    return color*(1.-.38*smoothstep(.968,1.,r));
}

// Six pairs flanking a narrow midgut, with a broader fore/hindgut.
// Daley & Edgecombe (2014), figs. 7, 9, 14. Centres and radii (mm),
// tissue colours and optical depths here are reconstruction choices.
AQUA_CONST float4 gutGlands[6]={
    {39.,1.5,8.2,6.4}, {20.,2.,9.0,7.3}, {0.,1.7,9.2,7.1},
    {-20.,1.1,8.7,6.7}, {-39.,.8,8.3,6.1}, {-57.,.5,7.5,5.5}
};

// Project soft volumes onto the viewing ray, in the bending body's
// own frame. Deeper structures lose contrast and broaden in the flesh.
float3 viscera(float3 p,float3 d){
    float t=clamp(-dot(p.yz,d.yz)/max(.01,dot(d.yz,d.yz)),0.,36.);
    float3 q=p+t*d;
    float wide=smoothstep(47.,69.,abs(q.x+9.));
    float radius=1.42+.069*t+wide*mix(3.9,1.1,smoothstep(80.,145.,-q.x));
    float gut=exp2(-dot(q.yz,q.yz)/(radius*radius)-t*.059);
    gut*=smoothstep(-153.,-123.,q.x)*(1.-smoothstep(92.,121.,q.x));
    float glands=0.;
    if(abs(p.x+9.)<99.){
        for(int i=0;i<6;i++){
            float4 g=gutGlands[i];
            for(int s=-1;s<=1;s+=2){
                float3 r=g.xyz*float3(1.,1.,s)-p;
                float depth=clamp(dot(r,d),0.,36.);
                float3 delta=r-d*depth;
                float width=g.w+.052*depth;
                glands+=exp2(-1.82*dot(delta,delta)/(width*width)-.054*depth);
            }
        }
    }
    return gut*float3(.328,.424,.415)+glands*float3(.281,.505,.562);
}

// The paired swimming muscles spread towards L5, then approach the
// axis again. A shallower layer than the gut, fanning into each root.
float muscleBundles(float3 p){
    float u=(111.333-p.x)*(12./248.);
    float tail=smoothstep(6.,13.,u);
    float reach=12.+11.*smoothstep(-.3,4.6,u)-16.*tail;
    float lateral=abs(p.z)-reach;
    float phase=u-.009*lateral+.006*p.y;
    float x=fract(phase)-.5;
    float y=p.y-.25*(reach-lateral);
    float2 r=float2(lateral,y)/(1.-.55*tail);
    float mass=exp2(-dot(r,r)*.0065)*(1.-smoothstep(.17,.5,abs(x)));
    float strand=phase*4.+.028*r.x+.011*r.y;
    float fibre=cos(6.2831853*strand)*(1.-smoothstep(.19,.53,fwidth(strand)));
    return mass*(.84+.16*fibre)*smoothstep(-.1,.54,u)*(1.-smoothstep(11.9,13.,u));
}

// The longitudinal coordinate advances once per flap pair. Across the
// back a pair of finely striated fields narrows towards each lateral end.
float3 cuticle(Surface v,float3 rayIn,AQUA_IMAGE tile,float incidence,float spec,float facing){
    float u=v.uv.x;
    float side=abs(v.uv.y);
    float t=fract(u);
    float dorsal=smoothstep(-.008,.010,v.local.y);
    float trunk=smoothstep(-.08,0.,u)*(1.-smoothstep(13.,13.09,u));
    float resolved=1.-smoothstep(.15,.60,fwidth(u));
    float dist=min(t,1.-t);
    float strain=float(v.compression);
    float fold=(1.-smoothstep(.012,.155,dist))*(.32+.68*dorsal)*(1.+.74*strain);
    // Sample the pigment bed along the refracted ray. The depth is
    // illustrative. Leave the specular film and folds on the surface.
    float3 normal=normalize(float3(v.restNormalId.xyz));
    float depth=mix(.00038,.00092,trunk)*(1.-.31*min(fold,1.));
    Surface bed=v;
    bed.local+=rayIn*(depth/max(.45,-dot(normal,rayIn)));
    float3 pigment=shellPigment(bed,tile);
    float field=smoothstep(.018,.21,side)*(1.-smoothstep(.74,.99,side));
    field*=dorsal*smoothstep(.04,.32,t)*(1.-smoothstep(.66,.89,t));
    float blade=asin(min(side,1.))*12.5+t*(.73+side*2.45)+.65*pigment.g;
    float fine=1.-smoothstep(.14,.54,fwidth(blade));
    float strands=cos(6.2831853*blade)*fine;
    // Milky muscle under a discontinuous amber pigment layer. Dense
    // flecks absorb more of the light returning through the tissue.
    float paired=smoothstep(.11,.42,side)*(1.-smoothstep(.63,.96,side))*dorsal;
    float thin=smoothstep(.55,.99,side);
    float soft=.44+.56*smoothstep(-.40,.36,u);
    float wrap=soft*(.31+.20*thin);
    float diffuse=saturate((incidence+wrap)/(1.+wrap));
    float clear=smoothstep(-.17,.115,pigment.g);
    float3 muscle=v.tint+float3(-.067,.003,.068);
    float3 c=mix(v.tint,muscle,soft*(.32+.65*clear));
    c+=pigment*mix(1.,.94-.42*clear,soft);
    float3 mm=v.local*1000.;
    float bundle=muscleBundles(mm+rayIn*7.);
    float window=(.42+.58*clear)*smoothstep(.04,.68,facing);
    c+=window*bundle*float3(.106,.087,.062);
    c-=window*(1.-.65*bundle)*viscera(mm,rayIn);
    float density=saturate(.73-pigment.g);
    float detail=trunk*resolved;
    c-=detail*paired*density*float3(.112,.084,.045);
    c+=detail*field*(float3(.035,.034,.025)+.052*strands);
    c*=1.-detail*fold*(.142+.135*paired)*density;
    c*=.69+.47*diffuse;
    float grazing=1.-facing;
    float through=soft*(.20+.80*thin)*saturate(.47-incidence)*grazing;
    c+=through*float3(.108,.080,.044);
    float gloss=.25-detail*(.070*fold+.031*field);
    float sheen=mix(pow(spec,48.),.39*pow(spec,13.)+.38*pow(spec,98.),soft);
    return c+gloss*sheen+float3(.072,.095,.114)*grazing*grazing;
}

// Fibres run across the thick root and continue into the translucent
// blade. The opaque and blended draws meet at span = .25.
float3 swimmingLobe(Surface v,float3 pigment,float diffuse,float spec,AQUA_INOUT(float) alpha){
    float u=v.uv.x,span=v.uv.y;
    float core=sin(u*3.14159265);
    float tissue=1.-smoothstep(.08,.43+.18*core,span);
    float edge=1.-smoothstep(.0,.077,min(min(u,1.-u),1.-span));
    float strand=37.*(1.-u)+.85*span+.44*sin(5.*u+span)+.68*pigment.g;
    float fine=1.-smoothstep(.5,2.6,fwidth(strand));
    float fibres=fine*pow(abs(sin(strand)),12.);
    float seam=smoothstep(.015,.27,span);
    // Short, closely spaced supports just beyond the muscle, along
    // the leading overlap. Their relief fades below pixel resolution.
    float support=10.5*(span-.22)/.29+.12*sin(u*16.+span*10.);
    float ribs=(1.-smoothstep(.17,.50,fwidth(support)))*pow(abs(cos(3.14159265*support)),4.);
    ribs*=smoothstep(.22,.28,span)*(1.-smoothstep(.44,.51,span));
    ribs*=smoothstep(.015,.082,u)*(1.-smoothstep(.16,.24,u));
    float3 base=mix(v.tint,float3(.544,.522,.448),tissue);
    base+=pigment*(.18+.43*tissue)+.066*fibres;
    base-=float3(.084,.091,.084)*ribs;
    base+=edge*mix(.15,-.066,tissue);
    // Occlusion under the curled lip fades as the lobe clears the flank.
    base*=mix(.52,1.,seam)*(.68+.42*diffuse);
    base+=.12*tissue*pow(spec,28.)+.045*core*tissue;
    if(v.kind==ShoreLobeBlade){
        float film=.285+.32*edge+.15*fibres+.30*(1.-span)+.09*ribs;
        alpha=mix(1.,film,smoothstep(.25,.46+.24*core,span));
    }
    return base;
}

// Smaller creases buckle only during compression. Use the gradient
// on the deformed surface so the ridges catch the light as the animal
// turns. Coordinates are locked to the cuticle, including in reflections.
float3 gatheredSkin(Surface v,float3 n){
    float u=v.uv.x, side=v.uv.y;
    float q=u-round(u);
    float phase=u*7.25+.17*sin(side*19.+u*1.63)+.078*sin(side*36.-u*3.6);
    float fade=1.-smoothstep(.17,.52,fwidth(phase));
    float band=1.-smoothstep(.08,.34,abs(q));
    float crease=cos(6.2831853*phase);
    float h=.00019*band*(crease-.28*crease*crease);
    float3 dx=dfdx(v.world),dy=dfdy(v.world);
    float3 x=cross(dy,n),y=cross(n,dx);
    float det=dot(dx,x);
    float3 gradient=(dfdx(h)*x+dfdy(h)*y)*sign(det)/max(1.e-12,abs(det));
    float buckle=smoothstep(.045,.67,float(v.compression));
    return normalize(n-gradient*rsqrt(1.+2.*dot(gradient,gradient))*(buckle*fade));
}

// Attenuate incident light through a local thickness in millimetres.
// The solids keep their depth and coverage. Only the free membranes
// transmit a background image, using the separate blended draw.
float3 transmittedLight(float thickness,float incidence,float forward,AQUA_INOUT(float) shade){
    float3 transmission=exp2(-float3(.21,.29,.39)*thickness);
    float back=saturate(.32-.68*incidence);
    float scatter=back*(.13+.46*forward*forward);
    shade*=1.-transmission.g*(.22+.62*back);
    return transmission*scatter;
}

// Shared by the street and the specimen viewer, before atmospheric effects.
float3 radiodontColor(Surface v,float3 n,float3 view,float3 light,AQUA_IMAGE pigmentMap,
        AQUA_FRAME f,AQUA_DEPTH shadow,bool submerged,AQUA_INOUT(float) alpha,AQUA_INOUT(float) shadeAmount){
    float3 c=v.tint;
    float3 sight=submerged ? normalize(float3(view.x,sqrt(.7778+view.y*view.y),view.z)) : view;
    float forward=saturate(-dot(sight,light));
    float incidence=dot(n,light);
    float facing=saturate(abs(dot(n,sight)));
    if(v.kind==ShoreCuticle)n=gatheredSkin(v,n);
    float diffuse=saturate(dot(n,light)),spec=saturate(dot(n,normalize(light+view)));
    if(v.kind==ShoreDorsalPlate || v.kind==ShoreSidePlate){
        c=headShield(v,shellPigment(v,pigmentMap),n,view,light);
        float lip=smoothstep(.80,.96,length(v.uv));
        c+=transmittedLight(mix(40.,3.2,lip),incidence,forward,shadeAmount);
    }else if(v.kind==ShoreMouth){
        float plate=v.uv.x, visibility=v.uv.y;
        c+=shellPigment(v,pigmentMap)*visibility*(1.-.55*plate);
        c*=.69+.47*diffuse;
        c+=visibility*(.26*pow(spec,48.)+.082*pow(1.-abs(dot(view,n)),2.));
    }else if(v.kind==ShoreCuticle){
        c=cuticle(v,tissueRay(v,sight),pigmentMap,dot(n,light),spec,facing);
        // Shorter paths across the rolled edge and between muscle crowns.
        float flank=smoothstep(.63,1.,abs(v.uv.y));
        float crease=1.-smoothstep(.02,.13,abs(v.uv.x-round(v.uv.x)));
        float chord=mix(29.,13.,flank)*(.18+.82*facing)*(1.-.41*crease);
#if TISSUE_MODE != TISSUE_BASE && TISSUE_MODE != TISSUE_FIN_ONLY
        c+=tissueLight(v,chord,incidence,facing,forward,false,f,shadow,shadeAmount);
#else
        c+=transmittedLight(chord,incidence,forward,shadeAmount);
#endif
    }else if(v.kind==ShoreAppendage){
        float thickness=max(0.,v.uv.x)*(.42+.58*facing);
        float thin=exp2(-.45*thickness);
        c+=shellPigment(v,pigmentMap)*(1.-.59*thin);
        c*=.69+.47*diffuse;
        c+=.19*pow(spec,32.)+.083*pow(1.-facing,2.);
        c+=transmittedLight(thickness,incidence,forward,shadeAmount);
    }else if(v.kind==ShoreEye){
        c=compoundEye(v,n,sight,light,shellPigment(v,pigmentMap));
        if(float(v.restNormalId.w)<float(AquaSwimWakes)){
            float stalk=smoothstep(1.,1.10,length(v.uv));
            c+=transmittedLight(mix(40.,1.6+10.*facing,stalk),incidence,forward,shadeAmount);
        }
    }else if(v.kind==ShoreLobeRoot || v.kind==ShoreLobeBlade){
        c=swimmingLobe(v,shellPigment(v,pigmentMap),diffuse,spec,alpha);
        // Soft light through the neighbouring lobes fills the shadow.
        shadeAmount*=1.-.48*smoothstep(.04,.39,v.uv.y);
    }else if(v.kind==ShoreTailRoot || v.kind==ShoreTailBlade){
        float u=v.uv.x, span=v.uv.y;
        float belly=4.*u*(1.-u);
        float rim=1.-smoothstep(.0,.085,min(min(u,1.-u),1.-span));
        float tissue=1.-smoothstep(.12,.53+.10*belly,span);
        float3 pigment=shellPigment(v,pigmentMap);
        // The seven blades are smoother than the swimming lobes. Let
        // the pigment and folds of the base fade into the clear margins.
        c=mix(c,float3(.563,.492,.376),tissue);
        c+=pigment*(.19+.52*tissue)+mix(.137,-.042,tissue)*rim;
        c*=mix(.61,1.,smoothstep(.0,.14,span))*(.69+.43*diffuse);
        float seam=pow(abs(sin(u*13.+.52*span+.69*pigment.g)),8.);
        c+=.13*pow(spec,36.)+.056*belly*tissue+.045*seam*(1.-smoothstep(.25,.86,span));
        shadeAmount*=1.-.43*smoothstep(.07,.40,span);
        if(v.kind==ShoreTailBlade){
            float film=.35+.29*rim+.22*(1.-span)+.086*seam;
            alpha=mix(1.,film,smoothstep(.25,.52+.10*belly,span));
        }
    }
    if(freeBlade(v.kind) || v.kind==ShoreLobeRoot || v.kind==ShoreTailRoot){
        float path=lobePath(v.uv.y,incidence);
#if TISSUE_MODE != TISSUE_BASE && TISSUE_MODE != TISSUE_SKIN_ONLY
        c+=tissueLight(v,path,incidence,facing,forward,true,f,shadow,shadeAmount);
#else
        c+=transmittedLight(path,incidence,forward,shadeAmount);
#endif
    }
    return c;
}

bool trilobitePart(Surface v){
    return v.kind==ShoreTrilobite || v.kind==ShoreTrilobiteLimb || (v.kind==ShoreEye && v.restNormalId.w>=half(AquaSwimWakes));
}

// A solid pattern through the shell. Each height slice has its own lattice
// offset, so the steep front of the head sees as much detail as the crown.
float shellNoise(float3 p){
    float2 offset=float2(113.,79.);
    float2 q=p.xy+floor(p.z)*offset;
    float t=fract(p.z);
    float value=mix(noise(q),noise(q+offset),t*t*(3.-2.*t));
    // Match the contrast of the original two-dimensional grain after
    // interpolation along the third axis.
    return .5+1.16*(value-.5);
}

float3 trilobiteColor(Surface v,float3 n,float3 view,float3 light,AQUA_IMAGE tile){
    float3 mm=v.local*1000.;
    float pixel=max(length(dfdx(mm)),length(dfdy(mm)));
    float3 w=float3(v.restNormalId.xyz);
    w*=w; w*=w; w/=max(.00001,w.x+w.y+w.z);
    float id=float(v.restNormalId.w)-float(AquaSwimWakes);
    float3 mottle=pigmentLayer(tile,mm/77.,w,.193*id);
    float3 halfDir=normalize(view+light);
    float facing=saturate(abs(dot(view,n)));
    if(v.kind==ShoreEye){
        // The small crescent visual surface faces outwards under its brow.
        float4 lens=eyeFacet(v.uv*float2(49.,11.));
        float detail=1.-smoothstep(.038,.17,pixel);
        float glint=saturate(dot(n,halfDir)+detail*.38*lens.z);
        float3 iris=v.tint*(.75+.54*saturate(dot(n,light))+detail*(.48*lens.x+.46*lens.y));
        return iris+.28*pow(glint,54.)+.082*pow(1.-facing,3.)+.055*mottle;
    }
    float3 c=v.tint;
    if(v.kind==ShoreTrilobiteLimb){
        float membrane=step(32.,v.uv.x)*(1.-step(64.,v.uv.x));
        c+=.38*mottle;
        c*=.54+.40*saturate(dot(n,light))+.18*(1.-facing);
        c+=float3(.16,.113,.060)*(.36+.64*membrane)*saturate(-dot(n,light));
        return c+.104*pow(saturate(dot(n,halfDir)),31.);
    }
    // Only the shields and free plates carry the mineralised surface.
    // See plate_u in olenoides.rs. Keep the ventral lining, coxae and
    // mouth subdued even when they are visible between flexing plates.
    if(v.uv.x<1.5){
        float sun=saturate(dot(n,light));
        return (c+.29*mottle)*(.57+.46*sun)+.060*pow(saturate(dot(n,halfDir)),18.);
    }

    // Pigment below the surface. Vary the hue more than the brightness
    // and keep the large markings independent of the reflective layer.
    float3 p=(2.*(mm.x+mm.y+mm.z)/3.-mm)+float3(7.,5.,3.)*id;
    float3 q=p*.164;
    float clouds=.65*shellNoise(q)+.35*shellNoise(q.yzx*2.13+7.1)-.5;
    float3 fine=pigmentLayer(tile,mm.zxy/23.8,w.zxy,.53-.103*id);
    float gray=dot(mottle+.38*fine,float3(.24,.63,.13));
    float slide=saturate(-v.uv.y);
    float inset=max(0.,v.uv.x-2.);
    float rim=1.-smoothstep(.04,2.35,inset);
    float edge=smoothstep(16.,23.,abs(mm.z));
    float shoulder=abs(mm.z)+1.75*clouds;
    float mantle=smoothstep(6.,9.,shoulder)*(1.-smoothstep(10.,13.,shoulder));
    float trace=smoothstep(12.1,13.1,shoulder)*(1.-smoothstep(13.1,14.6,shoulder));
    float dorsal=smoothstep(5.,9.,mm.y);
    float freckles=smoothstep(.68,.91,shellNoise(1.8*p+clouds))*(1.-smoothstep(.14,.55,pixel));
    c+=float3(.30,.27,.20)*gray+.063*mottle+float3(.096,.080,.051)*clouds;
    c+=float3(.078,.060,.029)*dorsal*(.41-.86*mantle+.49*trace);
    c+=float3(.091,.081,.053)*freckles*(.38+.58*edge+.49*trace);
    c+=float3(.048,.039,.024)*edge+float3(.044,.036,.026)*rim;
    c=mix(c,v.tint*float3(.83,.81,.76)+.08*gray,.71*slide);

    // Variably granulate cuticle and short, fine ridges along the free
    // margins. Fade the individual scales of relief before they alias.
    float3 grain=p*4.8;
    float density=shellNoise(.69*p);
    float pores=shellNoise(grain.zxy*2.14);
    float granules=smoothstep(.59-.24*density,.96,shellNoise(grain)+.18*(pores-.5));
    float resolved=1.-smoothstep(.055,.20,pixel);
    float relief=resolved*(1.-.84*slide);
    float phase=3.15*inset+.28*density+.12*clouds;
    float ridges=rim*smoothstep(.22,.63,density)*(1.-smoothstep(.19,.52,fwidth(phase)));
    float height=.016*granules+.005*pores+.022*fine.g;
    float ridge=.006*sin(6.2831853*phase);
    float2 gradient=float2(dfdx(height),dfdy(height))+ridges*float2(dfdx(ridge),dfdy(ridge));
    // Recover the same slope in the puddle and on the enlarged mount.
    float3 dx=dfdx(v.world)*1000.,dy=dfdy(v.world)*1000.;
    float3 rx=cross(dy,n),ry=cross(n,dx);
    float det=dot(dx,rx);
    float scale=max(length(dx),length(dy))/max(1.e-5,pixel);
    float3 slope=(rx*gradient.x+ry*gradient.y)*sign(det)*scale/max(1.e-9,abs(det));
    float3 micro=normalize(n-relief*clamp(slope,-.20,.20));
    c+=relief*(.020*(granules-.25)+.022*(pores-.50));

    // Broad satin reflection on the plates, a narrower sheen confined
    // to the smoother contact surfaces. The calcified core stays opaque.
    float sun=saturate(dot(micro,light));
    float shine=saturate(dot(micro,halfDir));
    float grazing=pow(1.-facing,3.);
    float coat=(.096+.035*slide)*pow(shine,17.)+.049*pow(shine,56.+32.*slide);
    return max(float3(.024,.024,.024),c)*(.580+.53*sun)
        +float3(.923,.978,1.)*coat+float3(.074,.087,.093)*grazing;
}

// 37 carries the axial distance and either signed cross-section height
// (-1..1) or a tract identifier. Only the internal tracts write depth.
float3 pikaiaColor(Surface v,float3 n,float3 view,float3 light,AQUA_INOUT(float) alpha){
    float u=v.uv.x,y=v.uv.y;
    float2 mm=float2(34.*u,1000.*(v.local.y+.64*v.local.z));
    float detail=1.-smoothstep(.046,.24,length(fwidth(mm)));
    float cloud=fbm(mm*float2(.83,1.6));
    float fleck=(noise(mm*23.)-.5)*detail;
    float3 pigment=v.tint;
    float granules=noise(mm*8.1+.4*cloud);
    if(y>3.5){
        // Fine sediment inside the gut, and a paler nerve cord.
        float bolus=smoothstep(.41,.65,noise(mm*float2(1.32,.58)));
        if(y<4.5) pigment=mix(float3(.49,.36,.218),float3(.21,.148,.088),bolus);
        return pigment*(.64+.27*dot(n,light)+.32*cloud+.26*granules+.34*fleck);
    }
    float facing=abs(dot(n,view));
    float rim=pow(1.-saturate(facing),2.3);
    float gloss=pow(saturate(dot(n,normalize(view+light))),53.);
    float trans=saturate(-dot(view,light));
    float septum=0.;
    if(y<1.5){
        float keel=smoothstep(.185,.25,u)*smoothstep(.48,.93,-y);
        float sail=smoothstep(.60,.78,u)*smoothstep(.08,.88,y);
        float film=max(keel,sail*.86);
        // Weak sigmoidal septa bend towards the head on the dorsal
        // side and continue faintly into the posterior dorsal fold.
        float bend=.76*exp(-9.*(y-.38)*(y-.38))+.29*exp(-13.*(y+.84)*(y+.84))-.37*y;
        float count=100.*u+1.52*sin(5.5*u)+.16*noise(float2(24.*u,7.));
        float phase=count+bend*(1.-.32*sail)+.13*cloud;
        float muscleFilter=1.-smoothstep(.17,.67,fwidth(phase));
        float band=fract(phase)-.5;
        float muscle=smoothstep(.034,.094,u)*(1.-.74*film)*muscleFilter;
        muscle*=.38+.52*cloud+.28*granules;
        septum=exp(-86.*band*band)*muscle;
        float fibre=sin(6.283185*phase)*muscle;
        float edge=exp(-390.*pow(1.-abs(y),2.));
        float blush=exp(-85.*(u-.095)*(u-.095)-4.*(y-.3)*(y-.3));
        pigment=mix(float3(.62,.65,.57),float3(.46,.535,.49),smoothstep(-.64,.86,y));
        pigment+=float3(.095,.003,-.025)*blush+float3(.095,.066,.034)*cloud;
        pigment+=.128*septum+.042*fibre+.112*fleck+.072*edge;
        float spot=smoothstep(.62,.88,noise(mm*12.)) * detail;
        float patches=smoothstep(.44,.83,noise(mm*float2(.65,2.3)+.21*granules));
        pigment-=float3(.095,.085,.067)*patches*(.26+.94*granules);
        pigment+=float3(.11,.096,.052)*smoothstep(.68,.85,granules)*detail;
        pigment-=float3(.20,.18,.135)*spot*(.3+.7*cloud);
        alpha=(.42+.22*cloud+.14*fleck)*(1.-.72*film)+.105*septum+.085*edge+.11*rim;
    }else{
        pigment+=.21*(cloud-.5)+.18*fleck+.11*(granules-.5);
        alpha=y<2.5 ? .51 : .44;
    }
    float front=smoothstep(-.45,.15,dot(n,view));
    alpha*=.41+.59*front;
    float wrap=.79+.28*dot(n,light)+.14*trans;
    return pigment*wrap+float3(.135,.16,.17)*rim+.265*gloss+.055*trans*septum;
}
