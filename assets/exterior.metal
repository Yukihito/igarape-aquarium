
// Room view. All intersections use the same world-space rays as the live tank.
namespace outside {
constant float frontZ=6., topY=5.63, thickness=.16;
constant float3 low=float3(-paneHalfWidth,paneBottom,rearZ);
constant float3 high=float3(paneHalfWidth,topY,frontZ);

struct Ray {
    float3 eye, dir, inv;
    float pixel;
};

float2 slab(Ray r,float3 a,float3 b) {
    float3 p=(a-r.eye)*r.inv,q=(b-r.eye)*r.inv;
    float3 near=min(p,q),far=max(p,q);
    return float2(max(near.x,max(near.y,near.z)),min(far.x,min(far.y,far.z)));
}

float stripe(float d,float halfWidth,float aa) {
    return 1.-smoothstep(halfWidth-aa,halfWidth+aa,abs(d));
}

// The soft stripes of a sunlit casement on lime plaster.
float3 plaster(float2 q,bool day) {
    float2 uv=float2(q.x+.43*q.y+5.7, q.y-.17*q.x);
    float sun=smoothstep(-13.,-9.,uv.x)*(1.-smoothstep(-1.,1.,uv.x));
    sun*=1.-.69*stripe(uv.x+5.7,.61,.58);
    sun*=1.-.79*stripe(uv.y-10.6,.48,.61);
    float mottling=fbm(float3(q*.46,2.5));
    float leaves=fbm(float3(uv*float2(.64,.83),1.4));
    sun*=1.-.72*smoothstep(.42,.73,leaves)*smoothstep(3.,11.,-q.x);
    float2 a=(q-float2(-3.,5.))*float2(.046,.096);
    float spill=exp(-dot(a,a));
    float shade=smoothstep(-2.,7.,q.y+.065*q.x);
    float3 base=day?float3(.42,.41,.38):float3(.135,.121,.101);
    base*=.62+.37*shade+.13*mottling-.013*q.x;
    base+=sun*(day?float3(.224,.209,.167):float3(.094,.052,.015));
    base+=spill*(day?float3(.181,.252,.266):float3(.36,.295,.17));
    base+=.033*(noise3(float3(q*12.,2.))-.5)+.022*(hash3(float3(floor(q*83.),1.))-.5);
    return base;
}

// Three matched slabs of vertical-grain walnut veneer.
float3 walnut(float2 q,bool day,float side,float pixel) {
    float u=(q.x+11.28)/7.52;
    float seam=(fract(u+.5)-.5)*7.52;
    float board=floor(u);
    if(side>0.){seam=1.;board=0.;}
    float x=q.x+board*1.17;
    float turn=noise3(float3(x*.78,q.y*.15,4.7));
    float fibre=x+.215*turn+.037*sin(q.y*1.3+x*.73)+.12*noise3(float3(x*2.,q.y*.29,1.7));
    float base=noise3(float3(x*2.85,q.y*.24,7.6));
    float grain=.28*base+.33*noise3(float3(fibre*10.,q.y*.31,2.6))
               +.19*noise3(float3(fibre*24.,q.y*1.6,8.));
    grain+=.07*cos(61.*fibre+3.*base);
    float3 wood=mix(float3(.217,.119,.065),float3(.64,.443,.287),grain);
    wood*=.84+.16*turn+.045*sin(board*1.94);
    wood*=.79+.21*smoothstep(.0,.49,-1.93-q.y);
    wood*=1.-.82*stripe(seam,.026,pixel);
    wood+=.072*stripe(seam-.043,.012,pixel);
    float sun=.62+.38*smoothstep(-10.,7.,-q.x+.6*q.y);
    return wood*(day?float3(1.08,1.07,1.04):float3(.57,.44,.31))*sun*(1.-.43*side);
}

float3 room(Ray r,bool day) {
    float back=(-19.-r.eye.z)/min(-.001,r.dir.z);
    float3 wall=r.eye+r.dir*back;
    float wallY=wall.y;
    float3 col=plaster(wall.xy,day);
    // Indirect light falling off at the return wall of the alcove.
    float edge=abs(wall.x)-36.;
    if(edge>0.) {
        float3 side=r.eye+r.dir*((sign(wall.x)*36.-r.eye.x)*r.inv.x);
        wallY=side.y;
        float curtain=sin(side.z*2.56+.038*side.y+sin(side.z*1.34));
        col=mix(col,plaster(float2(sign(wall.x)*(19.-.18*side.z),side.y),day)*
                   (.81+.095*curtain+.13*smoothstep(-19.,-8.,side.z)),smoothstep(0.,.26,edge));
    }
    col*=.81+.19*smoothstep(-7.,3.,wallY);
    float trim=wallY+13.;
    col*=.65+.35*smoothstep(.82,2.3,trim);
    col+=stripe(trim-.91,.025,.06)*(day?.098:.044);
    col*=1.-.43*stripe(trim-.83,.036,.05);
    // Ground the recessed plinth and carry its contact shadow onto the floor.
    if(r.dir.y<-.001) {
        float3 floorPoint=r.eye+r.dir*((-13.-r.eye.y)*r.inv.y);
        if(floorPoint.z> -19. && abs(floorPoint.x)<36.) {
            float2 d=max(abs(floorPoint.xz+float2(0.,1.5))-float2(11.28,7.77),0.);
            float occlusion=.27+.73*smoothstep(0.,3.4,length(d));
            float2 q=floorPoint.xz;
            float border=min(36.-abs(q.x),q.y+19.);
            occlusion*=.42+.58*smoothstep(0.,2.5,border);
            float aa=clamp(r.pixel*length(floorPoint-r.eye),.01,.24);
            float plank=floor(q.y/2.1+.5);
            float lines=stripe((fract(q.y/2.1)-.5)*2.1,.018,aa)
                       +stripe((fract(q.x/17.+.37*plank)-.5)*17.,.012,aa);
            float grain=noise3(float3(q*float2(.26,4.),5.));
            float daylight=softPanel(q,float2(-13.,-9.),float2(6.,10.),3.);
            float brightness=.85+.19*grain+.04*sin(plank*31.)-.22*lines;
            col=(day?float3(.48,.389,.293):float3(.215,.145,.079))*
                brightness*occlusion*(.72+.28*daylight);
        }
    }
    float2 hit=slab(r,float3(-11.28,-13.,-9.27),float3(11.28,-1.69,6.27));
    if(hit.x<hit.y) {
        float3 p=r.eye+hit.x*r.dir;
        float px=r.pixel*hit.x;
        bool side=abs(p.x)>11.279;
        float h=-p.y-1.69;
        col=walnut(float2(side?p.z:p.x,p.y),day,float(side),px);
        if(h<.25) {
            float edge=stripe(h-.06,.013,px);
            col=(day?.063:.031)+float3(.012,.016,.014)+.084*edge;
            if(h>.126)col*=.36;
            if(h<.001)col+=day?.21:.08;
        }
        if(h>10.85)col*=.22;
    }
    return col;
}

// Match the sand height where the substrate meets the two visible panes.
float bank(float2 q) {
    float path=.7+sin(q.y*.56)*1.35;
    float a=(q.x-path)/2.65;
    return -.40-.058*q.y+(1.-exp(-a*a))*(.36+.19*sin(q.x*.86+q.y*.68))
                   +.045*sin(q.x*2.2+q.y)*cos(q.y*1.6);
}

float3 soil(float2 q,float h,bool day) {
    float rock=noise3(float3(q*17.,4.2));
    float2 cell=q*float2(19.,22.);
    cell.x+=.5*fmod(floor(cell.y),2.);
    float grain=hash3(float3(floor(cell),5.6));
    float shell=1.-smoothstep(.18,.49,length(fract(cell)-.5));
    float dust=hash3(float3(floor(q*65.),.3));
    float sediment=.36+.21*noise3(float3(q*float2(1.6,7.),2.))+.26*rock+.18*dust;
    float3 sand=mix(float3(.12,.089,.067),float3(.75,.644,.49),sediment);
    float top=exp(-5.*h);
    float layer=h+.074*noise3(float3(q*float2(1.8,6.),2.3))+.085*rock;
    sand*=.40+.60*top;
    sand*=1.-.34*smoothstep(.32,.54,layer);
    sand+=.18*shell*(grain-.58)+.095*(dust-.45);
    sand+=.115*top*float3(.99,.99,.9);
    return sand*(day?1.:float3(.76,.69,.48));
}

float3 reflections(float3 p,float3 normal,Ray r,bool day) {
    float3 ray=reflect(r.dir,normal);
    float2 q=p.xy+ray.xy*22.;
    float window=softPanel(q,float2(-13.,4.),float2(4.,9.),.52);
    window*=(1.-.8*stripe(q.x+13.6,.26,.3))*(1.-.86*stripe(q.y-3.9,.25,.38));
    float sheen=softPanel(q,float2(12.,4.),float2(2.7,8.),.84);
    float3 color=float3(.72,.84,.88)*(window+.43*sheen)+float3(.17,.15,.128);
    return color*(day?1.:float3(.5,.38,.23));
}

// A moving upper surface and the pendant reflected in it.
float3 surface(Ray r,float3 p,bool day,constant AquaWaves& waves,texture2d<float> top) {
    float footprint=r.pixel*length(p-r.eye);
    float2 slope=surfaceWaves(p.xz,float2(footprint,0.),float2(0.,footprint/max(.04,-r.dir.y)),waves).xy;
    float3 reflected=reflect(r.dir,normalize(float3(-slope.x,1.,-slope.y)));
    float2 q=p.xz+reflected.xz*(8.19-p.y)/max(.035,reflected.y);
    float lamp=softPanel(q,float2(0.,-.45),float2(9.65,1.14),.29);
    lamp*=.83+.17*cos(12.*q.y);
    float glow=softPanel(q,float2(0.,-.45),float2(10.15,2.),1.6);
    float light=.7+.3*sin(6.*reflected.y+2.*reflected.x);
    float3 sky=day?float3(.49,.65,.67):float3(.18,.267,.225);
    constexpr sampler linear(coord::normalized,address::clamp_to_edge,filter::linear,mip_filter::linear);
    float2 uv=(p.xz-low.xz-2.05*slope)/(high.xz-low.xz);
    float4 image=top.sample(linear,uv,level(1.4));
    float3 submerged=(day?float3(.15,.223,.192):float3(.087,.12,.084))*(1.-image.a)
                    +image.rgb*(day?.76:.54);
    float fresnel=.04+.96*pow(1.-saturate(dot(-r.dir,normalize(float3(-slope.x,1.,-slope.y)))),5.);
    return mix(submerged,sky*(light+1.4*slope.y),fresnel)+(.75*lamp+.25*glow)*(day?float3(.91,.98,1.):float3(1.,.93,.61));
}

float3 glass(Ray r,float3 scene,float3 surroundings,bool day,constant AquaWaves& waves,texture2d<float> overhead) {
    float2 box=slab(r,low-thickness,high+float3(thickness,0.,thickness));
    if(box.x>=box.y)return surroundings;
    float3 p=r.eye+box.x*r.dir;
    float px=r.pixel*box.x;
    float2 water=slab(r,low,float3(high.x,waterSurfaceY,high.z));
    float3 col=surroundings;
    bool top=p.y>=topY-.0005;
    bool side=abs(p.x)>=paneHalfWidth+thickness-.0005;
    float3 n=side?float3(sign(p.x),0,0):float3(0,0,1);
    float u=side?p.z:p.x;
    float3 glare=reflections(p,n,r,day);
    if(water.x<water.y) {
        float3 entry=r.eye+r.dir*water.x;
        float3 exit=r.eye+r.dir*water.y;
        if(entry.y>=waterSurfaceY-.0005) {
            col=surface(r,entry,day,waves,overhead);
        } else {
            float d=bank(entry.xz)-entry.y;
            if(abs(d)<.15)d+=.014*(noise3(float3(entry*12.))-.5)+.013*(hash3(floor(entry*64.))-.5);
            col=scene;
            if(d>-.032) col=mix(col,soil(float2(u,entry.y),max(d,0.),day),smoothstep(-.032,.018,d));
            float falloff=1.-smoothstep(7.4,11.,abs(entry.x));
            col*=.89+.25*falloff;
            if(side)col*=float3(.65,.77,.79);
            float h=waterSurfaceY-entry.y;
            // A narrow, broken meniscus, just below the polished rim.
            h+=.009*sin(u*4.7)+.006*sin(u*8.75+.4);
            col*=1.-.46*stripe(h,.042,px);
            col+=float3(.16,.218,.195)*exp(-h*4.);
            col+=.23*stripe(h-.067,.012,px);
        }
    } else {
        col=mix(col,float3(.09,.22,.21),.125);
        float3 far=r.eye+r.dir*box.y;
        col+=.24*stripe(far.y-topY,.019,px);
        col*=1.-.49*stripe(far.y-topY+.077,.036,px);
    }
    float fresnel=pow(1.-abs(dot(n,r.dir)),5.);
    if(!top)col=mix(col,glare,.076+.21*fresnel);
    float edge=min(paneHalfWidth-abs(p.x),min(frontZ-p.z,p.z-rearZ));
    float vertical=side?min(frontZ-p.z,p.z-rearZ):paneHalfWidth-abs(p.x);
    float h=topY-p.y;
    float rim=top?edge:vertical;
    float base=p.y-paneBottom;
    if(rim<0. || (!top && (h<.08 || base<0.))) {
        float glint=top?.39:.14;
        float line=stripe(rim+.13,.013,px)+stripe(rim+.035,.012,px);
        col=col*.26+float3(.018,.135,.125)*(day?1.:.58)+line*glint;
        col+=float3(.33,.48,.44)*stripe(rim+.14,.008,px*.67)*smoothstep(.17,1.,glare.g+.4*float(top));
        col*=1.-.31*stripe(rim+.078,.032,px*.6);
        if(!top)col+=.32*stripe(h-.02,.014,px)+.16*stripe(base+.04,.015,px);
    }
    return col;
}

float3 pendant(Ray r,float3 col,bool day) {
    float3 light=day?float3(.9,.982,1.):float3(1.,.877,.57);
    float2 hit=slab(r,float3(-9.74,8.15,-1.62),float3(9.74,8.48,.72));
    float3 wire=r.eye+r.dir*((-.45-r.eye.z)*r.inv.z);
    if(wire.y>8.44) {
        float d=abs(wire.x)-7.46;
        float px=r.pixel*length(wire-r.eye)*.58;
        float cable=stripe(d,wire.y<8.74?.068:.014,px);
        col=mix(col,float3(.14+.15*stripe(d+.041,.014,px)),cable);
    }
    float3 plane=r.eye+r.dir*((.72-r.eye.z)*r.inv.z);
    float line=length(float2(max(0.,abs(plane.x)-9.55),plane.y-8.15));
    col+=light*(.21*exp(-line*5.)+.075*exp(-line*1.24));
    if(hit.x<hit.y) {
        float3 p=r.eye+hit.x*r.dir;
        float h=p.y-8.15;
        float px=r.pixel*hit.x;
        float metal=.13+.14*smoothstep(-10.,10.,-p.x)+.046*cos(39.*h);
        if(abs(p.x)>9.739)metal*=.57;
        if(h>.329)metal=.345+.09*stripe(p.z+.44,.59,.08)+.05*cos(38.*p.z);
        if(h>.329)metal-=.25*stripe(abs(p.x)-9.53,.029,px);
        col=metal*float3(.88,.95,1.)*(day?1.:.53);
        col+=.41*stripe(h-.31,.013,px);
        col*=1.-.64*stripe(h-.089,.018,px);
        if(h<.002)col=light;
        col+=light*stripe(h,.032,px);
    }
    return col;
}
} // namespace outside

fragment float4 presentExterior(Sky in [[stage_in]],texture2d<float> scene [[texture(0)]],
                               depth2d<float,access::read> opaque [[texture(2)]],
                               texture2d<half> bloom [[texture(4)]],texture2d<half> glow [[texture(5)]],
                               texture2d<float> overhead [[texture(6)]],
                               constant Frame& f [[buffer(0)]],constant uint& upscale [[buffer(1)]],
                               constant AquaWaves& waves [[buffer(2)]]) {
    constexpr sampler linear(coord::normalized,address::clamp_to_edge,filter::linear);
    float2 uv=in.uv*float2(.5,-.5)+.5;
    float2 size=float2(scene.get_width(),scene.get_height());
    float3 image=upscale?upscaleScene(in,scene):scene.read(uint2(uv*size)).rgb;
    bool day=whiteLight(f);
    if(f.forward.w==0.) {
        float2 coreUV=uv*size/(float(AquaBloomBlock)*float2(bloom.get_width(),bloom.get_height()));
        float2 haloUV=uv*size/(float(AquaBloomBlock*AquaBloomScale)*float2(glow.get_width(),glow.get_height()));
        float3 light=.205*float3(bloom.sample(linear,coreUV,level(0.)).rgb)
                     +.18*float3(glow.sample(linear,haloUV,level(0.)).rgb);
        image=develop(image,light,day);
    }
    float3 dir=normalize(f.forward.xyz+f.upTan.w*(in.uv.x*f.rightAspect.w*f.rightAspect.xyz+in.uv.y*f.upTan.xyz));
    outside::Ray ray={f.eyeTime.xyz,dir,1./copysign(max(abs(dir),float3(1e-6)),dir),2.*f.upTan.w/size.y};
    float3 roomColor=outside::room(ray,day);
    // At grazing angles the far side pane reflects the planting back
    // into the clear strip beside it. Reject occluding foreground pixels.
    float2 path=waterInterval(ray.eye,ray.dir);
    float3 end=ray.eye+ray.dir*path.y;
    if(path.x<path.y && abs(end.x)>paneHalfWidth-.001) {
        float4 clip=cameraClip(end,f);
        float depth=opaque.read(uint2(uv*size));
        if(depth>=clip.z/clip.w-.000003) {
            float reach=(end.z-rearZ)/max(.01,-dir.z);
            float3 point=end+float3(-dir.x,dir.y,dir.z)*reach;
            float4 reflected=cameraClip(point,f);
            float2 st=reflected.xy/reflected.w*float2(.5,-.5)+.5;
            float3 echo=scene.sample(linear,st,level(0.)).rgb;
            float amount=smoothstep(.2,3.8,reach)*smoothstep(.02,.30,abs(dir.x));
            amount*=1.-smoothstep(.32,.83,abs(dir.x));
            amount*=smoothstep(.0,.08,min(st.x,1.-st.x));
            image=mix(image,echo*float3(.67,.82,.80),.60*amount);
        }
    }
    float3 col=0.;
    float3 dx=dfdx(dir),dy=dfdy(dir);
    const float2 offsets[]={float2(-.375,.125),float2(.125,.375),float2(.375,-.125),float2(-.125,-.375)};
    for(uint i=0;i<4;i++) {
        float3 d=normalize(dir+dx*offsets[i].x+dy*offsets[i].y);
        outside::Ray sampleRay={ray.eye,d,1./copysign(max(abs(d),float3(1e-6)),d),ray.pixel};
        float3 glass=outside::glass(sampleRay,image,roomColor,day,waves,overhead);
        col+=.25*outside::pendant(sampleRay,glass,day);
    }
    return float4(col*(1.-.088*dot(in.uv,in.uv)),1.);
}
