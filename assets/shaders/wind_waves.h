#ifdef __METAL_VERSION__
#define WAVE_TABLE constant AquaWindPacket*
#define WAVE_UNROLL _Pragma("unroll")
float windMapWidth(AQUA_HALF_IMAGE field){return float(field.get_width());}
float4 pixelTap(AQUA_HALF_IMAGE field,float2 p){
    constexpr sampler s(coord::pixel,filter::linear,address::clamp_to_edge);
    return float4(field.sample(s,p));
}
#else
#define WAVE_TABLE StructuredBuffer<AquaWindPacket>
#define WAVE_UNROLL [unroll]
float windMapWidth(Texture2D field){return mapSize(field).x;}
float4 pixelTap(Texture2D field,float2 p){
    return field.SampleLevel(waterSampler,p/mapSize(field),0);
}
#endif

struct WindSurface {
    float2 energy;   // swell, ripple
    float2 slope;
    float elevation; // metres
    float3 curvature; // xx, xz, zz for the light on the bed
};

// Each packet keeps its heading and spacing until it dies. Use a
// different projection of the same eddies to break up each long crest.
void wavePacket(AQUA_INOUT(WindSurface) water,Bank bank,float2 q,float elapsed,float3 eddies,
                AquaWindPacket packet,float amplitude,float spacing){
    if(amplitude<=0.)return;
    float2 dir=packet.direction;
    float k=packet.k,phase=packet.phase;
    float local=dot(eddies,float3(float2(packet.rotation),packet.angle));
    float a=amplitude*smoothstep(-.46,.37,local)*1.48;
    float crest=k*dot(q,dir)-1.12*sqrt(k)*elapsed+phase;
    water.slope+=dir*(a*sin(crest));
    water.elevation+=(a/k)*cos(crest);
    // Differentiate the same crests for the caustics, treating the
    // much slower modulation of the amplitude as locally constant.
    // Bilinear reconstruction attenuates a sinusoid by about
    // 1 - (k*spacing)^2/12 averaged over a grid cell. Compensate its
    // curvature only. The analytic path passes zero spacing.
    float kh=k*spacing;
    float curvatureK=k*(1.+kh*kh/12.);
    water.curvature+=float3(dir.x*dir.x,dir.x*dir.y,dir.y*dir.y)*(a*curvatureK*cos(crest));

    // Mirror each incoming crest across the local tangent. At contact the
    // phases coincide, but the normal component of the slope reverses.
    float incidence=-dot(dir,bank.normal);
    if(bank.gain>0. && incidence>0.){
        float2 back=reflect(dir,bank.normal);
        float echo=crest+2.*k*bank.distance*incidence;
        float b=a*bank.gain*smoothstep(0.,.35,incidence)*exp(-.055*k*bank.distance);
        water.slope+=back*(b*sin(echo));
        water.elevation+=(b/k)*cos(echo);
        water.curvature+=float3(back.x*back.x,back.x*back.y,back.y*back.y)*(b*curvatureK*cos(echo));
    }
}

// Across the flooded strip the clock differs from the origin by less
// than one interval. Keep slots -3 through +2 for both the current gust
// and its predecessor, including the wind grid beyond the waterline.
float firstGust(float t){
    return floor(windClock(float2(0.,0.),t)/gustInterval)-float(AquaGustSlots/2);
}

// Only the envelope, distortion and reflection vary across a wave packet.
// Share its random heading, frequency and phase across all three paths.
AquaWindPacket windPacket(uint lane,float t){
    float id=firstGust(t)+float(lane/AquaPacketsPerGust);
    int j=int(lane%AquaPacketsPerGust);
    // Two leading trains, then two generations of four trailing trains.
    bool front=j<2;
    int train=front?j:(j-2)%4;
    bool fine=train>=2;
    float2 downwind=gustDirection(gustShear(id));
    float3 r=random3(float2(id,120+j));
    float angle=(train%2==0?1.:-1.)*(front?mix(.38,.94,r.x):mix(.08,fine?1.03:.72,r.x));
    float k=front?mix(69.,112.,r.y):fine?mix(76.,143.,r.y):mix(32.,59.,r.y);
    float phase=r.z*2.*3.14159265;
    float2 dir=downwind*cos(angle)+float2(-downwind.y,downwind.x)*sin(angle);
    float change=.42+.19*random3(float2(id,141+train)).x;
    AquaWindPacket value={dir,k,phase,float2(cos(phase),sin(phase)),angle,change};
    return value;
}

// Sample the current and preceding time slots so tails can cross a boundary.
// Within the flooded strip the front delay remains positive and even the
// longest tail ends before the second boundary. No per-frame random state.
WindSurface windWaves(float2 p,float t,AQUA_IMAGE shoreline,
                      WAVE_TABLE table,float spacing){
    float clock=windClock(p,t);
    float slot=floor(clock/gustInterval);
    WindSurface water={float2(0.,0.),float2(0.,0.),0.,float3(0.,0.,0.)};
    for(int i=0;i<2;i++){
        float id=slot-float(i);
        Gust g=quietGust();
        if(!gustAt(p,clock,id,g))continue;
        float age=g.age,duration=g.duration;
        float ripple=smoothstep(0.,.48,age)*(1.-smoothstep(.56*duration,duration+.75,age));
        float swell=smoothstep(.06,.94,age)*(1.-smoothstep(.73*duration,duration+2.,age));
        if(ripple+swell==0.)continue;
        Bank bank=bankAt(shoreline,p);
        float strength=gustStrength(g);
        water.energy=max(water.energy,strength*float2(swell,ripple));

        float elapsed=t+3.-g.delay;
        float2 downwind=g.direction;
        float3 eddies=noise3((p-downwind*(.085*elapsed))*2.95+id)-.5;
        float2 q=p+.021*eddies.xy+.012*(noise3(p*9.-.41*elapsed).yz-.5);
        // Two oblique trains can cross at the leading edge. Replace them
        // with a broader spread of short, overlapping crests behind it.
        float front=1.-smoothstep(.42,1.18+.35*g.power,age);
        int index=clamp(int(id-firstGust(t)),0,int(AquaGustSlots)-1);
        int base=index*AquaPacketsPerGust;
        WAVE_UNROLL
        for(int j=0;j<2;j++){
            wavePacket(water,bank,q,elapsed,eddies,table[base+j],.007*strength*ripple*front,spacing);
        }
        WAVE_UNROLL
        for(int j=0;j<4;j++){
            bool fine=j>=2;
            float rise=fine?ripple*(1.-front):swell*(1.-.55*front);
            float life=age/(duration+(fine?.75:2.));
            float change=table[base+2+j].change;
            float blend=smoothstep(change-.21,change+.21,life);
            WAVE_UNROLL
            for(int generation=0;generation<2;generation++){
                float fade=generation==0?1.-blend:blend;
                float a=strength*rise*(fine?.006:.010)*fade;
                wavePacket(water,bank,q,elapsed,eddies,table[base+2+j+4*generation],a,spacing);
            }
        }
    }
    return water;
}

// Cache only the wind shared by the surface and the caustics. Keep the
// lattice fixed to the street as the camera moves. One texel spans 1.5 to
// 6 mm depending on focus distance (shortest wavelength is about 44 mm).
float gridStep(AQUA_FRAME f){
    return clamp(f.forward.w*.002,.0015,.006);
}
float2 gridCenter(AQUA_FRAME f){
    float step=gridStep(f);
    float2 center=f.eyeTime.xz+f.forward.xz*min(3.,f.eyeTime.y/max(.01,-f.forward.y));
    return round(center/step)*step;
}
// A column can feed the surface at y=0 or caustics on submerged
// geometry. Refraction lifts the bottom, so the full physical depth
// is conservative. Include the cubic footprint and raster coverage.
bool waveVisible(float2 p,AQUA_FRAME f){
    // Bound the full water column down to 50 cm (deepest hollow is 32 cm).
    const float halfDepth=.25;
    float3 d=float3(p.x,-halfDepth,p.y)-f.eyeTime.xyz;
    float2 slope=f.upTan.w*float2(f.rightAspect.w,1.);
    float2 xy=float2(dot(d,f.rightAspect.xyz),dot(d,f.upTan.xyz));
    float2 span=dot(d,f.forward.xyz)*slope;
    float2 vertical=float2(f.rightAspect.y,f.upTan.y);
    float2 fall=f.forward.y*slope;
    float2 margin=(3.*gridStep(f)+.005)*(1.+slope);
    return all(xy-span<=margin+halfDepth*abs(vertical-fall)) &&
           all(-xy-span<=margin+halfDepth*abs(vertical+fall));
}
// The envelope varies much more slowly than the crests. Store it next
// to the curvature so all receivers share the same moving modulation.
float causticGain(float2 p,float t,float2 energy){
    float peak=max(energy.x,energy.y);
    if(peak<=0.)return 0.;
    return peak*(.24+noise(p*3.+.14*t));
}
// Catmull-Rom interpolation. Combine the two middle weights of each
// axis into a hardware linear sample and omit the tiny corner terms.
float4 interpolateWind(float2 texel,AQUA_HALF_IMAGE field){
    float2 cell=floor(texel)+.5;
    float2 a=fract(texel),b=1.-a;
    float2 low=-.5*a*b*b,high=-.5*a*a*b;
    float2 mid=1.-low-high;
    float2 uv=cell+a*(.5+a*(2.-1.5*a))/mid;
    float4 c=pixelTap(field,uv);
    float4 u=pixelTap(field,float2(cell.x-1.,uv.y))-c;
    float4 v=pixelTap(field,float2(cell.x+2.,uv.y))-c;
    float4 x=pixelTap(field,float2(uv.x,cell.y-1.))-c;
    float4 y=pixelTap(field,float2(uv.x,cell.y+2.))-c;
    return c+mid.y*(low.x*u+high.x*v)+mid.x*(low.y*x+high.y*y);
}
// The surface reads xy (slope) and w (ripples). The bed reads xyz
// (curvature) and w (modulated light intensity). Keep cubic sampling
// for reflections, where subpixel wires reveal even small slope errors.
float4 windSample(float2 p,AQUA_FRAME f,AQUA_HALF_IMAGE field,AQUA_IMAGE shoreline,
                  WAVE_TABLE packets,bool bed){
    float2 offset=(p-gridCenter(f))/gridStep(f);
    float radius=.5*windMapWidth(field);
    float inside=radius-max(abs(offset.x),abs(offset.y));
    // Blend back to the analytic solution around the edge of the cache
    // and as the view tilts toward the horizon.
    float blend=smoothstep(2.,10.,inside)*f.focus.w;
    float4 cached=0.;
    if(blend>0.){
        cached=bed?pixelTap(field,offset+radius+.5):interpolateWind(offset+radius,field);
    }
    if(blend>=1.)return cached;
    WindSurface w=windWaves(p,f.eyeTime.w,shoreline,packets,0.);
    float4 exact=bed?float4(w.curvature,causticGain(p,f.eyeTime.w,w.energy)):float4(w.slope,w.energy);
#ifndef __METAL_VERSION__
    // The Windows surface cache reuses the spare swell channel.
    if(!bed)exact.z=w.elevation;
#endif
    return mix(exact,cached,blend);
}
float caustic(float3 p,AQUA_FRAME f,float pixel,AQUA_HALF_IMAGE field,AQUA_IMAGE shoreline,
               WAVE_TABLE packets){
    const float onset=.004;
    if(p.y>=-onset || pixel>=.009)return 0.;
    float4 wind=windSample(p.xz,f,field,shoreline,packets,true);
    float strength=wind.w*(1.-smoothstep(.002,.009,pixel));
    if(strength<=0.)return 0.;
    float3 h=wind.xyz*1.42;
    float area=abs((1.+h.x)*(1.+h.z)-h.y*h.y);
    float fold=1.-smoothstep(0.,.24+pixel*16.,area);
    return (fold*fold*.176-.019)*strength*smoothstep(onset,.064,-p.y);
}
#undef WAVE_UNROLL
#undef WAVE_TABLE
