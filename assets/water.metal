// native/gpu.h and its layout checks are prepended when embedding this shader.
using Frame = AquaFrame;
using Vertex = AquaVertex;
using Pose = AquaPose;
// Only the vertex output can carry Metal clip distances.
#define SURFACE_FIELDS \
    float4 position [[position]]; \
    float3 world, normal, tint; \
    float3 restPosition; \
    float2 uv; \
    float material [[flat]]; \
    float3 fishAxis [[flat]]; \
    float4 tetraLight [[flat]]; \
    float surfaceDetail;
struct Surface { SURFACE_FIELDS };
struct ClippedSurface {
    SURFACE_FIELDS
    float facing [[clip_distance]] [1];
};

#undef SURFACE_FIELDS

float hash3(float3 p) {
    p=fract(p*float3(.1031,.1030,.0973));
    p+=dot(p,p.yxz+33.33);
    return fract((p.x+p.y)*p.z);
}
float noise3(float3 p) {
    float3 i=floor(p), f=fract(p);
    f=f*f*(3.-2.*f);
    return mix(mix(mix(hash3(i),hash3(i+float3(1,0,0)),f.x),
                   mix(hash3(i+float3(0,1,0)),hash3(i+float3(1,1,0)),f.x),f.y),
               mix(mix(hash3(i+float3(0,0,1)),hash3(i+float3(1,0,1)),f.x),
                   mix(hash3(i+float3(0,1,1)),hash3(i+float3(1,1,1)),f.x),f.y),f.z);
}
float fbm(float3 p) { return .55*noise3(p)+.28*noise3(2.07*p+5.1)+.17*noise3(4.3*p+2.7); }
float3 turn(float3 p,float4 a) {
    float s=sin(a.y),c=cos(a.y);
    float x=p.x*c-p.y*s;
    return float3(x*cos(a.x)-p.z*sin(a.x),p.x*s+p.y*c,x*sin(a.x)+p.z*cos(a.x));
}
// Working tips around the food basin, from outer maxilliped to mandible.
// Geometry and food both sample the same stroke in shrimp-local coordinates.
constant float3 oralRest[5]={
    float3(.335,.158,.048),float3(.307,.158,.036),float3(.304,.167,.029),
    float3(.280,.178,.015),float3(.260,.185,.008)
};
float clawPhase(Pose animal,int index,float side) {
    return fract(animal.attitude.z*.16*(1.18+.035*index)+(side<0.?.25:0.));
}
float mouthActivity(Pose animal,float food,float grip) {
    return (.18+.82*food)*(1.-grip)*(1.-animal.attitude.w);
}
float3 oralTip(int part,float phase,float side,float activity,float flex) {
    float beat=fract(2.*phase);
    float comb=smoothstep(.13,.43,beat)*(1.-smoothstep(.58,.96,beat));
    float rake=smoothstep(.39,.66,beat)*(1.-smoothstep(.73,.98,beat));
    float press=smoothstep(.57,.76,beat)*(1.-smoothstep(.83,1.,beat));
    float3 travel[5]={
        float3(-.005,.004,-.007)*comb,float3(-.016,.010,-.012)*comb,
        float3(-.024,.011,-.014)*comb,float3(-.020,.007,-.007)*rake,
        float3(-.002,.004,-.006)*press
    };
    return (oralRest[part]+travel[part]*(activity*flex))*float3(1.,1.,side);
}
// Two linked arms on each side. The front pair alternates half a cycle
// apart. Each cycle has a contact, a loaded lift and an empty return.
void feedingClaw(Vertex v, Pose animal, device const AquaShrimpRig* rigs, thread float3& p, thread float3& n) {
    int slot=int(v.uv.x), index=slot/4, pair=slot%2;
    float side=slot%4<2 ? -1. : 1.;
    float4 food=rigs[index].feeding[0];
    float grip=rigs[index].feeding[1].x, radius=rigs[index].feeding[1].y;
    float phase=fract(clawPhase(animal,index,side)+.50*pair);
    float lift=smoothstep(.19,.50,phase)*(1.-smoothstep(.57,.97,phase));
    float pinch=smoothstep(.08,.19,phase)*(1.-smoothstep(.52,.59,phase));
    float3 root=float3(.188+.070*pair,.195,side*.039);
    float floorY=side<0. ? rigs[index].feeding[1].z : rigs[index].feeding[1].w;
    float3 sweep=float3(.31+.05*pair,floorY,side*.105);
    float3 touch=mix(sweep,food.xyz+float3(.12*radius,.19*radius,side*.76*radius),food.w);
    float activity=mouthActivity(animal,food.w,grip);
    float3 mouth=oralTip(2,phase,side,activity,1.);
    float3 tip=mix(touch,mouth,lift);
    float arc=4.*lift*(1.-lift);
    tip+=arc*float3(.012,0.,side*.027);
    // The two short pairs relax separately under the head. Keep the
    // food constraint last so a carried wafer stays between the claws.
    if(animal.attitude.w>0.) {
        float drift=animal.attitude.z*(.64+.09*pair)+side*1.36+pair*2.2;
        float3 rest=float3(-.065+.032*pair+.014*sin(drift),
                           -.085+.019*pair+.014*cos(drift),side*(.057+.009*sin(1.4*drift)));
        float tuck=smoothstep(.07+.12*pair+.06*side,1.,animal.attitude.w);
        tip=mix(tip,root+rest,tuck);
    }
    tip=mix(tip,touch,grip);
    float gape=mix(.021,.004,pinch);
    gape=mix(gape,.006,grip);
    if(v.uv.y>4.5) {
        // The claw opens and leaves while the same particle stays in the comb.
        float3 held=mix(tip,mouth,smoothstep(.50,.57,phase));
        held=mix(held,oralTip(3,phase,side,activity,1.),smoothstep(.68,.72,phase));
        held=mix(held,oralTip(4,phase,side,activity,1.),smoothstep(.81,.84,phase));
        held=mix(held,float3(.254,.196,0.),smoothstep(.85,.92,phase));
        float swallowed=smoothstep(.90,.95,phase);
        float flake=food.w*(1.-grip)*(1.-animal.attitude.w)*smoothstep(.08,.19,phase)
                    *(1.-swallowed)*min(.012,radius*.31);
        // An irregular shaving from the wafer sits within the brush tips.
        float chips=.82+.21*noise3(p*2.8+float(slot));
        p=held+p*float3(.85,.48,.77)*flake*chips;
        return;
    }
    float3 wrist=tip+float3(-.035,.028,side*.016);
    float3 chord=wrist-root;
    float d=max(length(chord),.001);
    float3 axis=chord/d;
    float3 pole=float3(-.44,-.28,side*.80);
    float3 elbow=(root+wrist)*.5 + normalize(pole-axis*dot(axis,pole))
                 *sqrt(max(.00005,.119*.119-.25*d*d));
    float3 palm=mix(wrist,tip,.44);
    float3 nodes[5]={root,elbow,wrist,palm,tip+float3(v.jawGill.x*gape,0.,0.)};
    int j=int(v.uv.y);
    float3 tangent=normalize(nodes[min(4,j+1)]-nodes[max(0,j-1)]);
    float3 across=normalize(cross(tangent,abs(tangent.z)<.9?float3(0,0,1):float3(0,1,0)));
    n=across*p.x+cross(tangent,across)*p.y;
    float spread=p.z;
    p=nodes[j]+n*v.motion;
    if(j==4) p+=v.jawGill.y*float3(-.005*v.jawGill.x+.005*spread,-.009,side*.004*spread);

}
// Rotate each ray about its own attachment. The outer fin sweeps wider
// in a turn. The inner fin feathers back earlier in the stroke.
void pectoral(Vertex v,Pose fish,float time,thread float3& p,thread float3& n) {
    float side=n.z, u=v.uv.x, reach=v.uv.y, span=v.motion;
    bool angel=v.tint.x==7.;
    float steer=clamp(-side*fish.breathing.z*(angel?1.05:.62),-1.,1.);
    float drive=fish.breathing.w;
    float idle=4.*drive*(1.-drive);
    float phase=v.tint.z;
    float rate=(angel?10.6:(v.tint.x==6.?17.4:15.7))*(1.+.065*sin(phase*2.));
    float stroke=time*rate+phase+.22*sin(time*1.6+phase)+.20*side-.52*steer;
    // The base leads the tip and the leading rays lead the soft lower web.
    float wave=stroke-1.28*reach-.85*u;
    float sweep=.29+.84*drive+.46*max(steer,0.)+.22*min(steer,0.);
    float power=(.075+.22*idle+.13*abs(steer))*(1.+.35*steer);
    float angle=sweep+power*sin(wave)+.09*sin(3.14159*u);
    float free=smoothstep(.14,.29,angle)*(1.-smoothstep(1.42,1.56,angle));
    angle=clamp(angle,.14,1.56);
    float pitch=.15-u*(.42+.21*drive)+(.07+.09*idle)*cos(wave)-.11+.12*drive;
    float c=cos(angle), s=sin(angle), flat=cos(pitch);
    p+=span*float3(1.-c*flat,sin(pitch),side*s*flat);
    // Tilt the reflection with the delayed sweep and cupping of the fan.
    float slope=angle-1.28*reach*power*cos(wave)*free;
    float twist=(.28*cos(3.14159*u)-.85*power*cos(wave))*free;
    n=normalize(float3(sin(slope),twist*reach,side*cos(slope)));
}

// Integrate a unit tangent down the pelvic ray so a faster glide sweeps
// the filament back without stretching it. Carry its cross-section along.
void pelvicRay(Vertex v,Pose fish,float time,thread float3& p,thread float3& n) {
    float side=v.motion, reach=v.uv.y;
    float phase=v.tint.z;
    float span=.832+.035*sin(phase)+.016*side;
    float3 hinge=float3(.182,-.177,side*.052);
    float3 center=hinge;
    float3 tang, across, lateral;
    for(int i=0;i<=6;i++) {
        float t=reach*min((float(i)+.5)/6.,1.);
        float2 flow=mix(fish.pelvic.xy,fish.pelvic.zw,smoothstep(.08,.92,t));
        float ripple=sin(2.13*time+phase+side*.92-3.85*t);
        float sweep=.045+.33*t+(.27+1.39*t)*min(flow.x,.65)+.127*t*ripple+.044*side;
        float spread=side*(.17-.10*t+.045*sin(1.64*time+phase-2.*t));
        float drift=spread+flow.y*(.59*t-.082)+.043*t*ripple;
        across=float3(cos(sweep),-sin(sweep),0.);
        tang=float3(-sin(sweep)*cos(drift),-cos(sweep)*cos(drift),sin(drift));
        lateral=cross(tang,across);
        if(i<6) center+=tang*(span*reach/6.);
    }
    p=center+across*(p.x-hinge.x)+lateral*(p.z-hinge.z);
    n=across*n.x+lateral*n.z;
}

// Carry the body wave into the web. Only the free margin cups and
// lags behind the stroke. The buried base retains the exact skin pose.
void flexFin(Vertex v,Pose fish,float time,float wave,thread float3& p,thread float3& n) {
    float reach=v.uv.y, beat=fish.attitude.w;
    bool angel=v.tint.x==7.;
    float ripple=sin(3.2*time+float(v.animal)-2.7*reach+3.*p.y);
    if(v.tint.y==1.) {
        float lobe=(v.uv.x-9.)/9.;
        float load=reach*reach*(.34+.66*lobe*lobe);
        float curl=.043*beat*sin(wave-1.32*reach+.3*lobe)+.009*ripple-.011*fish.breathing.z;
        p.z+=load*curl;
        p.y+=(angel?.017:.011)*load*lobe*beat*cos(wave-reach);
        n.x+=n.z*load*curl*6.;
        n.y+=n.z*reach*reach*lobe*curl*(angel?4.:7.);
    } else if(v.tint.y==0.) {
        float free=angel?smoothstep(.0,.47,v.motion):reach*reach;
        float curl=(angel?.037:.009)*free*(.51*ripple+beat*sin(wave-1.8*reach)-.53*fish.breathing.z);
        p.z+=curl;
        n.y-=sign(p.y)*n.z*curl*(angel?3.8:16.);
    } else if(v.tint.y==4.) {
        float side=sign(v.position.z);
        float spread=fish.breathing.w+.14*ripple-.17*side*fish.breathing.z;
        p.z+=side*reach*(.033*spread-.011);
        p.y-=reach*(.024*spread-.008);
        n.y+=n.z*side*.30*spread;
    }
}

// Both passes rotate with the current. A stem node and its leaf bases
// use exactly the same term. The second pulse trails along each blade.
float2 currentAt(float phase) {
    return float2(.057*sin(phase)+.022*sin(1.89*phase+.47),
                  .021*sin(phase)+.023*cos(1.31*phase-.34));
}
// Leaf::material offsets the foreground grass and scarlet pairs by two.
float leafSeed(float pigment) {
    float seed=abs(pigment);
    return seed>1.5 ? seed-2. : seed;
}
void swayPlant(Vertex v,float time,thread float3& p,thread float3& n) {
    float stem=v.jawGill.y;
    float phase=time*1.13+v.jawGill.x-.95*stem;
    if(stem>0.) p.xz+=stem*currentAt(phase);
    if(v.material==11.)return;
    float amount=max(0.,v.motion-stem);
    float t=v.uv.y;
    // amount = t^2 * flexible length. Delay grows down the leaf and
    // reaches the tip last, including when the flow reverses.
    float delay=.26*t+.99*sqrt(amount)+.31*t*leafSeed(v.tint.y);
    float2 flow=currentAt(phase-delay);
    float3 bend=float3(flow.x,-.62*v.tint.z*flow.x,flow.y);
    p+=amount*bend;
    float3 rotation=float3(-flow.y,0.,flow.x)*t*1.65;
    n+=cross(n,rotation);
}

// In the rear of a rummy, interpret the lateral wave as a function of
// distance along the spine. With dz/ds known, dx/ds = sqrt(1 - (dz/ds)^2).
// Integrate the lost forward projection from just behind the operculum.
// Four Gauss nodes capture the bend even when the tail reverses mid-stroke.
float rummyShortening(float station,float phase,float k,float bend) {
    float span=.10-station;
    float4 x=.10-span*float4(.06943184,.33000948,.66999052,.93056816);
    float4 s=(.28-x)/1.05, wave=phase+4.1*x;
    float4 dz=4.1*k*s*s*cos(wave)-(2./1.05)*s*(k*sin(wave)+bend);
    float4 loss=1.-sqrt(max(.01,1.-dz*dz));
    return span*dot(loss,float4(.17392742,.32607258,.32607258,.17392742));
}

void deform(Vertex v,constant Frame& f,device const Pose* poses,device const AquaShrimpRig* rigs,thread float3& p,thread float3& n) {
    p=float3(v.position); n=float3(v.normal);
    if(v.animal>=0.) {
        Pose animal=poses[int(v.animal)];
        if(v.material==20.) {
            if(v.motion>0.) {
                // A flake breaks free and closes into the mouth.
                p=turn(p*animal.breathing.w,animal.attitude)+animal.breathing.xyz;
                n=turn(n,animal.attitude);
                return;
            }
            float3 cut=animal.pelvic.xyz;
            float edge=dot(p,cut)-.40;
            p-=cut*max(0.,edge)*.92;
            n=mix(n,cut,smoothstep(-.06,.18,edge)*.86);
        }
        if(v.material==16.) {
            int slot=int(v.uv.x), j=int(v.uv.y);
            device const auto& chain=rigs[slot/AquaLegs].walking[slot%AquaLegs];
            float3 axis=normalize(chain[min(j+1,int(AquaJoints)-1)].xyz-chain[max(j-1,0)].xyz);
            float3 side=normalize(cross(axis,abs(axis.z)<.9?float3(0,0,1):float3(0,1,0)));
            n=side*p.x+cross(axis,side)*p.y;
            p=chain[j].xyz+n*v.motion*animal.center.w;
            return;
        }
        if(v.material>=13.) {
            float weight=v.motion;
            if(v.material==15.) {
                int slot=int(v.jawGill.x), j=int(v.jawGill.y);
                device const auto& chain=rigs[slot/AquaFeelers].feelers[slot%AquaFeelers];
                float3 axis=normalize(chain[min(j+1,int(AquaFeelerNodes)-1)].xyz-chain[max(j-1,0)].xyz);
                float3 side=normalize(cross(axis,float3(0.,1.,0.)));
                n=cross(axis,side)*n.x-side*n.y;
                p=chain[j].xyz+n*weight;
            } else if(v.material==25.) {
                int index=int(v.tint.x);
                float side=v.tint.y;
                float phase=clawPhase(animal,index,side);
                float activity=mouthActivity(animal,rigs[index].feeding[0].w,rigs[index].feeding[1].x);
                p+=oralTip(int(v.tint.z),phase,side,activity,v.motion);
            } else if(v.material==17. || v.material==21.) {
                feedingClaw(v,animal,rigs,p,n);
            } else if(v.material==18.) {
                float rowing=animal.attitude.w;
                // Pair 0 is posterior. Its stroke leads the next pair toward the head.
                float beat=animal.attitude.z*4.35-v.tint.x*1.02;
                float recovery=.5+.5*cos(beat);
                float flex=smoothstep(.22,1.,weight);
                float sweep=rowing*(.66+.90*sin(beat)-.48*flex*recovery);
                float3 root=float3(v.jawGill,v.tint.y);
                // Rotating in the sagittal plane opens the folded paddle below the abdomen.
                float cs=cos(sweep),sn=sin(sweep);
                float3 blade=p-root;
                blade.xy=float2(cs*blade.x-sn*blade.y,sn*blade.x+cs*blade.y);
                blade.z*=1.-.58*rowing*flex*recovery;
                p=root+blade;
                n.xy=float2(cs*n.x-sn*n.y,sn*n.x+cs*n.y);
            }
            if(v.material<=19. || v.material>=21.) {
                float4 motion=animal.breathing;
                if(v.material==19.) {
                    p.z*=1.+motion.w*v.uv.y;
                }
                // Bend distal segments first, then carry them through the
                // proximal joints. Swimmerets and fan inherit the same bends.
                if(v.material==13. || v.material==18. || v.material==19. || v.material==22.) {
                    float station=p.x;
                    for(int j=2;j>=0;--j) {
                        float3 pivot=float3(-.095-.15*j,.237-.034*j,0.);
                        float weight=1.-smoothstep(pivot.x-.072,pivot.x+.015,station);
                        float4 bend=float4(-motion.y*weight*.48,-motion.z*weight*.58,0.,0.);
                        p=pivot+turn(p-pivot,bend);
                        n=turn(n,bend);
                    }
                }
                float c=cos(motion.x), s=sin(motion.x);
                p.yz=float2(c*p.y-s*p.z,s*p.y+c*p.z);
                n.yz=float2(c*n.y-s*n.z,s*n.y+c*n.z);
            }
        } else {
            // The inside lining shares its outer edge weights with the lips
            // and gill covers. Both the colour pass and shadow pass use these poses.
            float jaw=v.jawGill.x*animal.breathing.x;
            float gill=v.jawGill.y*animal.breathing.y;
            // Upper lip reaches forward, lower jaw rotates down and back.
            float advance=jaw*(jaw>0. ? .68 : .07);
            p+=float3(advance+.48*abs(gill),jaw,gill);
            n.x+=5.*gill*n.z-8.*jaw*n.y;
            if(v.material>=5. && v.material<=7.) {
                // Optical curvature is steeper than the exposed cap of the
                // cornea. Rotate it with the head before evaluating reflections.
                float2 eye=float2(v.tint.y,v.tint.z);
                if(v.material==7.) {
                    // One continuous optical surface over both dark and
                    // reflective iris sectors, independent of the socket rim.
                    // Keep the slope linear until fragment normalization.
                    float3 cap=float3(float2(.28,.115)+1.36*eye,sign(p.z));
                    n=mix(cap,n,smoothstep(1.04,1.17,length(eye)));
                } else {
                    float cornea=1.-smoothstep(.62,1.04,length(eye));
                    n=normalize(n+float3(.55*eye.x,.64*eye.y,0.)*cornea);
                }
                // Rotate the corneal cap and its normal as a unit. Both
                // sides turn towards +X. Keep the socket and cheek fixed.
                if(dot(eye,eye)<1.) {
                    float4 gaze=animal.gaze;
                    float side=sign(p.z);
                    float angle=(side<0.?gaze.x:gaze.y)*(1.-smoothstep(.59,1.,length(eye)));
                    float c=cos(angle), s=side*sin(angle);
                    float2 pivot=float2(gaze.z,side*gaze.w);
                    float2 q=p.xz-pivot;
                    p.xz+=float2((c-1.)*q.x+s*q.y,(c-1.)*q.y-s*q.x);
                    n.xz=float2(c*n.x+s*n.z,c*n.z-s*n.x);
                }
            }
            bool paired=v.material==8. && v.tint.y==2.;
            // Follow the body's bend only at the hinge of a pectoral.
            float station=p.x+(paired?v.motion:0.);
            float a=animal.attitude.z, tail=saturate((.28-station)/1.05);
            float wave=a+4.1*station;
            float k=.155*animal.attitude.w;
            // The head leads into the turn. The tail follows the curved
            // path even as the travelling wave subsides between kicks.
            float bend=.058*animal.breathing.z;
            float offset=k*sin(wave)+bend;
            if(v.material==8. && v.tint.y==3.) pelvicRay(v,animal,f.eyeTime.w,p,n);
            float dz=4.1*k*tail*tail*cos(wave)-1.905*tail*offset;
            bool rummy=v.material==6. || (v.material==8. && v.tint.x==6.);
            if(rummy && station<.10) {
                // Sweep the section (including buried fin rays) around
                // the bent spine. Ease into rotation behind the gills.
                float s=dz*smoothstep(.0,.16,.10-station);
                float c=sqrt(max(.01,1.-s*s));
                p.x+=rummyShortening(station,a,k,bend)-s*p.z;
                p.z*=c;
                n.xz=float2(c*n.x-s*n.z,s*n.x+c*n.z);
                dz-=s;
            }
            p.z+=tail*tail*offset;
            if(paired) pectoral(v,animal,f.eyeTime.w,p,n);
            else if(v.material==8. && v.tint.y!=3.) flexFin(v,animal,f.eyeTime.w,wave,p,n);
            n.x-=dz*n.z;
        }
        p=turn(p*animal.center.w,animal.attitude)+animal.center.xyz;
        n=turn(n,animal.attitude);
    } else if(v.motion>0.) {
        swayPlant(v,f.eyeTime.w,p,n);
    }
}
float4 cameraClip(float3 p,constant Frame& f) {
    float3 v=p-f.eyeTime.xyz;
    float z=dot(v,f.forward.xyz);
    return float4(dot(v,f.rightAspect.xyz)/(f.rightAspect.w*f.upTan.w),
                  dot(v,f.upTan.xyz)/f.upTan.w,(z-.07)*(50./(50.-.07)),z);
}
constant float2 lightHalfSize=float2(12.,10.);
constant float lightDepthRange=28.;
float3 lightClip(float3 p,constant Frame& f) {
    float3 q=p-float3(0.,1.,-1.);
    return float3(float2(dot(q,f.lightRight.xyz),dot(q,f.lightUp.xyz))/lightHalfSize,
                  .50-dot(q,f.light.xyz)/lightDepthRange);
}
vertex float4 shadowVertex(uint id [[vertex_id]],device const Vertex* v [[buffer(0)]],
        constant Frame& f [[buffer(1)]],device const Pose* poses [[buffer(2)]],
        device const AquaShrimpRig* rigs [[buffer(3)]]) {
    float3 p,n; deform(v[id],f,poses,rigs,p,n);
    return float4(lightClip(p,f),1.);
}
float3 waterTint(float h,constant Frame& f);
bool tetraCaudal(float material,float2 tint) {
    return material==8. && tint.y==1. && (tint.x==5. || tint.x==6.);
}
vertex ClippedSurface habitatVertex(uint id [[vertex_id]],device const Vertex* vs [[buffer(0)]],
        constant Frame& f [[buffer(1)]],device const Pose* poses [[buffer(2)]],
        device const AquaShrimpRig* rigs [[buffer(3)]]) {
    Vertex v=vs[id]; ClippedSurface o; deform(v,f,poses,rigs,o.world,o.normal);
    o.fishAxis=0.;
    o.tetraLight=0.;
    if((v.material==5. || v.material==6. || tetraCaudal(v.material,v.tint.xy)) && v.animal>=0.) {
        Pose fish=poses[int(v.animal)];
        float4 bounce=fish.pelvic;
        float3 water=waterTint(fish.center.y+.85,f);
        o.tetraLight=float4(mix(water,bounce.rgb,bounce.w),fish.center.w);
    }
    if(v.material==5. && v.animal>=0.)
        o.fishAxis=turn(float3(1.,0.,0.),poses[int(v.animal)].attitude);
    if((v.material==7. || (v.material==8. && v.tint.x==7. && v.tint.y==0.)) && v.animal>=0.)
        o.fishAxis=turn(float3(0.,0.,1.),poses[int(v.animal)].attitude);
    o.restPosition=float3(v.position);
    if(v.material>=15. && v.material<=18.) {
        // Limb rings store a unit circle and a joint index, not a bind pose.
        // Unroll their chain by its resting link lengths before sampling pigment.
        float seed=v.animal;
        if(v.material==16. || v.material==17.) {
            const float walking[4]={0.,.184,.368,.410};
            const float feeding[5]={0.,.119,.238,.260,.290};
            int j=int(v.uv.y);
            float along=v.material==16. ? walking[min(j,3)] : feeding[j];
            o.restPosition=float3(float2(v.position.xy)*v.motion,along);
            seed+=3.47*v.uv.x;
            // Branch gradually after the common palm.
            o.restPosition.x+=.009*v.jawGill.x*max(0.,v.uv.y-3.);
        } else if(v.material==15.) {
            seed+=5.71*v.uv.x;
        }
        o.restPosition+=fract(seed*float3(.618,.414,.732))*3.;
    }
    o.position=cameraClip(o.world,f); o.uv=float2(v.uv); o.material=v.material; o.surfaceDetail=v.motion;o.tint=float3(v.tint);
    if(v.material==2.) o.surfaceDetail=v.jawGill.y>0. ? v.jawGill.x : 1.;
    // Clip the open corneal cap at its silhouette, also in the SSAO depth pass.
    o.facing[0]=v.material==14. ? dot(o.normal,f.eyeTime.xyz-o.world) : 1.;
    // The underwater view has a soft continuation of the sand. The
    // exterior view ends at the physical pane, including in the AO pass.
    if(f.lightRight.w>0. && v.material==0.)
        o.facing[0]=min(11.-abs(o.world.x),min(o.world.z+9.,6.-o.world.z));
    return o;
}
// Depth change per unit of shadow UV on the receiving triangle. The light
// camera is orthographic and texture V runs opposite to its up vector.
float2 receiverDepthGradient(float3 p,constant Frame& f) {
    float3 plane=cross(dfdx(p),dfdy(p));
    float facing=dot(plane,f.light.xyz);
    float2 slope=float2(dot(plane,f.lightRight.xyz),-dot(plane,f.lightUp.xyz));
    return 2.*lightHalfSize*slope*sign(facing)
        /(lightDepthRange*max(abs(facing),max(.15*length(plane),1e-12)));
}
float shadowAt(float3 p,float ndl,constant Frame& f,depth2d<float> shadow,float2 gradient=0.) {
    float3 q=lightClip(p,f);
    float2 uv=q.xy*float2(.5,-.5)+.5;
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float2 texel=1./float2(shadow.get_width(),shadow.get_height());
    float2 dz=gradient*texel;
    // Follow the receiver plane at each tap. Allow for the remaining one
    // texel on each axis within a hardware bilinear comparison.
    float bias=max(.00024+.00055*(1.-saturate(ndl)),abs(dz.x)+abs(dz.y)+.00001);
    constexpr float2 taps[]={float2(-.8,-.45),float2(.5,-.8),float2(.8,.55),float2(-.5,.8)};
    float sum=0.;
    for(uint i=0;i<4;i++) {
        float2 offset=1.25*taps[i];
        sum+=shadow.sample_compare(s,uv+texel*offset,q.z-bias+dot(dz,offset));
    }
    return .25*sum;
}
constant float waterSurfaceY=5.14;
constant float rearZ=-9.;
constant float paneBottom=-1.5;
constant float paneHalfWidth=11.;
// Follow the shadow camera's light direction up to the ripples. All surfaces
// along one light ray see the same opening in the canopy above the tank.
float2 surfacePoint(float3 p,constant Frame& f) {
    return p.xz+(waterSurfaceY-p.y)*f.light.xz/f.light.y;
}
float sunPool(float2 q,float t) {
    float wave=.15*sin(q.y*1.42+t*.38)+.09*sin(q.y*3.9-t*.55+q.x);
    float x=q.x+wave+.20*cos(q.y*.76+t*.19);
    float gap=exp(-1.32*(x+1.44)*(x+1.44))+.74*exp(-2.3*(x-1.38)*(x-1.38))
             +.62*exp(-1.84*(x+4.74)*(x+4.74));
    float leaf=noise3(float3(q*float2(.96,.66),t*.063));
    // Uneven slits break a broad pool into narrower shafts. Retain a
    // common direction over a run of water while the wave fronts travel.
    float ripple=q.x+.052*sin(q.y*1.2+t*.61)+.073*sin(q.x*3.7-t*.38);
    float strand=.55*sin(ripple*10.+.15*q.y+leaf*1.1)+.45*sin(ripple*17.1-.29*q.y+.43*t);
    return smoothstep(.18,1.12,gap*(.75+.43*leaf+.35*strand)+.64*(leaf-.44)+.13*strand);
}
// For height A sin(phase), xy is the surface slope and z approximates
// convergence of refracted rays (-Laplacian of height). A broad lamp
// softens fine ripples in the projected light, without shifting the crests.
float3 waveSample(float2 heading,float k,float phase,float steepness,float span) {
    float amplitude=steepness*(1.-smoothstep(1.,3.8,span));
    float blur=1.+.012*k*k;
    return float3(heading*cos(phase),k*sin(phase)/(blur*blur))*amplitude;
}
// Crossing wave trains, with shorter ripples disappearing as the footprint
// of a pixel spreads across the surface towards the far glass.
float3 surfaceWaves(float2 q,float2 dx,float2 dy,constant AquaWaves& waves) {
    float3 result=0.;
    for(uint i=0;i<AquaWaveCount;i++) {
        float4 train=waves.trains[i];
        float2 k=train.xy;
        float phase=dot(k,q)+train.z;
        float span=abs(dot(k,dx))+abs(dot(k,dy));
        result+=waveSample(normalize(k),length(k),phase,train.w,span);
    }

    float3 ring=waves.ring.xyz;
    for(uint i=0;i<AquaSplashes;i++) {
        float4 entry=waves.splashes[i];
        if(entry.w==0.) break;
        float2 r=q-entry.xy;
        float d=length(r);
        float age=entry.z;
        float offset=d-ring.z*age;
        if(abs(offset)>.95) continue;
        float2 radial=r/max(.04,d);
        float span=ring.x*(abs(dot(radial,dx))+abs(dot(radial,dy)));
        float envelope=smoothstep(.0,.045,age)*(1.-smoothstep(.06,1.5,age));
        float phase=ring.x*d-ring.y*age;
        float strength=1.24*entry.w*envelope*exp(-8.*offset*offset);
        result+=waveSample(radial,ring.x,phase,strength,span);
    }
    return result;
}
bool whiteLight(constant Frame& f) { return f.light.w>.5; }

// Measure the separation along the light ray, including on a sloping bank.
// Distribute each ray between adjacent penumbra widths before averaging so
// that a gap between fish stays lit. The remaining weight is the contact term.
kernel void classifyShadows(uint2 id [[thread_position_in_grid]],constant Frame& f [[buffer(1)]],
                            depth2d<float,access::read> shadow [[texture(0)]],
                            depth2d<float,access::read> bed [[texture(1)]],
                            texture2d<half,access::write> bands [[texture(2)]]) {
    float floorDepth=bed.read(id);
    float4 sum=0.;
    // A wide overhead fixture by day, a narrower directional source at dusk.
    float spread=lightDepthRange*(whiteLight(f)?.57:.33);
    for(uint y=0;y<2;y++) for(uint x=0;x<2;x++) {
        float gap=(floorDepth-shadow.read(2*id+uint2(x,y)))*spread;
        float4 w=smoothstep(float4(.14,.42,.90,1.85),float4(.42,.90,1.85,3.7),float4(gap));
        sum+=w-float4(w.yzw,0.);
    }
    bands.write(half4(sum*.25),id);
}

// Four bilinear reads reconstruct a cubic B-spline. Its footprint doubles
// with each mip level and moves continuously across the light's texel grid.
float4 softCoverage(texture2d<half> bands,float2 uv,uint mip) {
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,mip_filter::nearest);
    float2 size=float2(bands.get_width(mip),bands.get_height(mip));
    float2 p=uv*size-.5, t=fract(p), a=1.-t;
    float2 left=(1.+3.*a+3.*a*a-2.*a*a*a)/6.;
    float2 x0=(floor(p)+.5-a*a*a/(6.*left))/size;
    float2 x1=(floor(p)+1.5+t*t*t/(6.*(1.-left)))/size;
    float4 upper=mix(float4(bands.sample(s,float2(x1.x,x0.y),level(mip))),
                     float4(bands.sample(s,x0,level(mip))),left.x);
    float4 lower=mix(float4(bands.sample(s,x1,level(mip))),
                     float4(bands.sample(s,float2(x0.x,x1.y),level(mip))),left.x);
    return mix(lower,upper,left.y);
}

// Resolve once in light space. The narrowest filtered footprint is already
// two texels across, even when the camera zooms in on a grain of sand.
kernel void resolvePenumbra(uint2 id [[thread_position_in_grid]],
                           texture2d<half> bands [[texture(0)]],
                           texture2d<half,access::write> penumbra [[texture(1)]]) {
    float2 uv=(float2(id)+.5)/float2(penumbra.get_width(),penumbra.get_height());
    float soft=softCoverage(bands,uv,1).r+softCoverage(bands,uv,2).g
              +softCoverage(bands,uv,3).b+softCoverage(bands,uv,4).a;
    penumbra.write(half4(saturate(soft)),id);
}

float2 bedCoverage(Surface in,constant Frame& f,texture2d<half> bands,texture2d<half> penumbra) {
    if(in.material!=0. && in.material!=10.) return 0.;
    float2 uv=lightClip(in.world,f).xy*float2(.5,-.5)+.5;
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear);
    float projected=dot(float4(bands.sample(s,uv,level(0.))),float4(1.));
    return float2(projected,penumbra.sample(s,uv,level(0.)).r);
}

// A broad white panel centred over the sand. Use the wave intersection
// rather than the screen position so panning never moves the pool of light.
float fixture(float2 q) {
    float2 d=(q-float2(-.55,.68))*float2(.154,.222);
    return 1.11-.76*smoothstep(.12,1.55,dot(d,d));
}
float overheadLight(float3 p,texture3d<half> canopy) {
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear);
    // XZ slices from habitat::canopy. Look just above the surface itself.
    float3 uv=(p.xzy+float3(11.,9.,1.5+.10))/float3(22.,15.,7.);
    return float(canopy.sample(s,uv,level(0.)).r);
}
float3 waterTint(float h,constant Frame& f) {
    if(whiteLight(f))
        return mix(float3(.03,.112,.131),float3(.67,.885,.928),smoothstep(-.35,6.75,h));
    return mix(float3(.025,.107,.10),float3(.27,.435,.365),smoothstep(-.8,6.3,h));
}
float2 waterInterval(float3 eye,float3 ray) {
    float3 invRay=1./copysign(max(abs(ray),float3(1e-6)),ray);
    float3 a=(float3(-paneHalfWidth,paneBottom,rearZ)-eye)*invRay;
    float3 b=(float3(paneHalfWidth,waterSurfaceY,6.)-eye)*invRay;
    float3 entry=min(a,b), exit=max(a,b);
    return float2(max(0.,max(entry.x,max(entry.y,entry.z))),min(exit.x,min(exit.y,exit.z)));
}

// Store the accumulated sunlit part of each view ray. Sampling at the
// fragment's own distance keeps light behind a fish out of its silhouette.
constant float shaftRange=20.;
kernel void lightShafts(uint2 id [[thread_position_in_grid]],constant Frame& f [[buffer(1)]],
                        depth2d<float> shadow [[texture(0)]],
                        texture3d<half,access::write> volume [[texture(1)]]) {
    if(id.x>=volume.get_width() || id.y>=volume.get_height()) return;
    float2 size=float2(volume.get_width(),volume.get_height());
    float2 ndc=(float2(id)+.5)/size*float2(2.,-2.)+float2(-1.,1.);
    float3 dir=normalize(f.forward.xyz+(ndc.x*f.rightAspect.w*f.rightAspect.xyz+ndc.y*f.upTan.xyz)*f.upTan.w);
    float3 eye=f.eyeTime.xyz;
    float2 interval=waterInterval(eye,dir);
    float startAir=f.lightRight.w;
    float step=(startAir>0.?30.:shaftRange)/float(volume.get_depth()-1);
    float sum=0.;
    constexpr sampler compare(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    volume.write(half4(0.),uint3(id,0));
    for(uint i=1;i<volume.get_depth();i++){
        float start=max(interval.x,startAir+float(i-1)*step);
        float end=min(interval.y,startAir+float(i)*step);
        if(end>start) {
            float3 p=eye+dir*((start+end)*.5);
            float3 light=lightClip(p,f);
            float visible=shadow.sample_compare(compare,light.xy*float2(.5,-.5)+.5,light.z);
            float lit=sunPool(surfacePoint(p,f),f.eyeTime.w);
            sum+=visible*lit*lit*(end-start)*exp(-.065*(start-interval.x));
        }
        volume.write(half4(half(sum)),uint3(id,i));
    }
}

float3 throughWater(float3 rgb,float3 point,constant Frame& f,texture3d<half> volume) {
    float3 eye=f.eyeTime.xyz, ray=point-eye;
    float2 interval=waterInterval(eye,ray);
    float nearT=interval.x,farT=min(1.,interval.y);
    float distance=length(ray)*max(0.,farT-nearT);
    if(distance<=0.) return rgb;
    bool white=whiteLight(f);
    float3 extinction=white?float3(.036,.031,.029):float3(.080,.070,.064);
    float3 transmitted=exp(-distance*extinction);
    float scatter=1.-exp(-distance*(white?.027:.065));
    float3 mid=eye+ray*mix(nearT,farT,.5);
    float4 clip=cameraClip(point,f);
    float2 uv=clip.xy/max(clip.w,1.e-6)*float2(.5,-.5)+.5;
    float slices=float(volume.get_depth());
    float range=f.lightRight.w>0.?30.:shaftRange;
    float z=(.5+(slices-1.)*(length(ray)-f.lightRight.w)/range)/slices;
    constexpr sampler linear(coord::normalized,address::clamp_to_edge,filter::linear);
    float shafts=float(volume.sample(linear,float3(uv,z),level(0.)).x);
    if(white) {
        float3 haze=mix(float3(.077,.145,.161),waterTint(mid.y,f),.18);
        return rgb*transmitted+haze*scatter+float3(.011,.013,.014)*shafts;
    }
    float3 veilingLight=mix(float3(.17,.235,.20),waterTint(mid.y,f),.45);
    return rgb*transmitted+veilingLight*scatter+float3(.022,.023,.016)*shafts;
}
float2 shellPigment(Surface in, texture2d_array<float> shells) {
    constexpr sampler tissue(coord::normalized,s_address::clamp_to_edge,t_address::repeat,
                             filter::linear,mip_filter::linear);
    if(in.material==13.) {
        float tips=smoothstep(0.,.014,in.uv.x)*(1.-smoothstep(.985,1.,in.uv.x));
        return tips*shells.sample(tissue,in.uv,uint(in.tint.y+.5)).rg;
    }
    // Sample a sparse ventral region on the eyestalks and tail blades.
    // Rest coordinates keep the grains attached when the tail spreads.
    bool tail=in.material==19.;
    if(!tail && in.material!=23.) return 0.;
    float3 p=in.restPosition;
    // Keep the tail sample on the unjointed part of the source shell.
    float2 uv=float2(p.x+(tail?1.32:.48),.75+.60*p.z+.14*p.y);
    uint animal=uint((tail?in.surfaceDetail:in.tint.y)+.5);
    return .75*shells.sample(tissue,uv,animal).rg;
}
// Shallow relief in undeformed body coordinates. Screen derivatives transfer
// height slopes to the articulated shell; subpixel relief fades with distance.
float3 cuticleNormal(Surface in) {
    float3 n=normalize(in.normal);
    if(in.material!=13.) return n;
    float3 local=in.restPosition;
    float footprint=max(length(dfdx(local)),length(dfdy(local)));
    float2 frequencies=float2(115.,248.);
    float2 resolved=1.-smoothstep(float2(.22),float2(.70),footprint*frequencies);
    float seed=14.6*in.tint.y;
    float2 height=float2(noise3(local*frequencies.x+seed),
                         noise3(local.zxy*frequencies.y+float3(11.7,seed,3.2)));
    float2 amplitude=float2(.00148,.00043)*in.tint.x*resolved*(1.-smoothstep(.94,1.055,in.uv.x));
    float3 dx=dfdx(in.world),dy=dfdy(in.world);
    float3 across=cross(dy,n),along=cross(n,dx);
    float area=dot(dx,across);
    float3 slope=across*dot(dfdx(height),amplitude)+along*dot(dfdy(height),amplitude);
    return normalize(n-slope*(sign(area)/max(abs(area),1e-12)));
}

// Thin cuticle carries separate warm and brown granules. A denser patch
// admits more local peaks, leaving clear gaps even around a bent joint.
float2 limbFlecks(float3 rest,float density) {
    float3 q=rest*445.;
    float footprint=max(length(dfdx(q)),length(dfdy(q)));
    float patch=noise3(q*.14);
    float occupancy=saturate(density*(.63+.77*patch));
    float2 field=float2(noise3(q),noise3(q*1.37+float3(3.1,8.4,2.6)));
    float2 threshold=mix(float2(.82,.85),float2(.45,.57),occupancy);
    float2 coverage=smoothstep(threshold,threshold+.17,field);
    // Beyond pixel resolution retain the mean tint, not individual glints.
    float2 mean=float2(.37,.18)*occupancy*occupancy+.012*occupancy;
    float2 unresolved=smoothstep(.24,.94,footprint*float2(1.,1.37));
    return mix(coverage,mean,unresolved)*smoothstep(0.,.12,density);
}

float sandGrain(float3 q) {
    float g=noise3(q);
    return .80+.30*g+.10*smoothstep(.78,.92,g);
}

float filteredSandGrain(float3 p) {
    float3 q=p*123.;
    float3 dx=dfdx(q),dy=dfdy(q);
    float footprint=max(length(dx),length(dy));
    if(footprint<=.20) return sandGrain(q);
    constexpr float mean=.952; // Mean tint including the rare bright grains.
    if(footprint>=4.5) return mean;
    // Integrate four quadrants over the projected pixel, which stretches
    // along the bed at grazing angles. Broad patches are shaded separately.
    float offset=.25*smoothstep(.20,.55,footprint);
    float3 a=(dx+dy)*offset,b=(dx-dy)*offset;
    float grain=.25*(sandGrain(q+a)+sandGrain(q-a)+sandGrain(q+b)+sandGrain(q-b));
    return mix(grain,mean,smoothstep(1.5,4.5,footprint));
}

// Average the narrow exponential midrib over one pixel across the leaf.
float filteredMidrib(float u) {
    float halfWidth=max(.5*fwidth(u),.0001);
    float2 edges=u+float2(-halfWidth,halfWidth);
    float2 integral=sign(edges)*(1.-exp(-28.*abs(edges)));
    return (integral.y-integral.x)/(56.*halfWidth);
}

// The original raised cosine has seven harmonics. Its sharp crest softens
// first; the broad rib remains until even its spacing falls below a pixel.
float filteredLeafRibs(float phase) {
    float cyclesPerPixel=fwidth(phase)*.15915494;
    float c=cos(phase);
    if(cyclesPerPixel<.03) return pow(.5+.5*c,7.);
    constexpr float mean=3432./16384.;
    if(cyclesPerPixel>=.5) return mean;
    constexpr float weights[7]={6006.,4004.,2002.,728.,182.,28.,2.};
    float sum=mean, previous=1., current=c;
    for(int k=0;k<7;k++) {
        float resolved=1.-smoothstep(.22,.50,cyclesPerPixel*float(k+1));
        sum+=(weights[k]/16384.)*current*resolved;
        float next=2.*c*current-previous;
        previous=current;
        current=next;
    }
    return max(0.,sum);
}

float3 waterBackground(float3 dir,constant Frame& f,texture3d<half> volume);

// Small groups of reflectors on the undeformed skin. Each group can be
// absent, bright turquoise or briefly silver as its own tilt catches light.
// Integrate to the local mean before the spacing falls below a pixel.
float cardinalGlints(float2 pos,float footprint,float seed,float density,float angle,float fleck) {
    float resolved=1.-smoothstep(.31,.94,footprint);
    float mean=density*(.11+.18*exp(-6.*angle*angle));
    if(resolved<=0. || density<=0.) return mean;
    float2 cell=floor(pos), uv=fract(pos);
    float sum=0.;
    for(int i=0;i<4;i++) {
        float2 corner=float2(i&1,i>>1);
        float3 key=float3(cell+corner,seed);
        float rank=hash3(key);
        float presence=smoothstep(rank,rank+.12,density*1.12);
        if(presence<=0.) continue;
        float2 jitter=float2(hash3(key+1.73),hash3(key+8.61))-.5;
        float2 d=uv-corner-.77*jitter;
        float tilt=hash3(key+4.39)-.5;
        d.y+=1.36*jitter.x*d.x;
        float radius=.25+.19*jitter.y+.32*fleck;
        float aa=.084+.45*footprint;
        float spot=1.-smoothstep(radius-aa,radius+aa,length(d*float2(.89,1.14)));
        float error=angle+.96*tilt;
        sum+=presence*spot*(.34+.53*rank+3.8*exp(-82.*error*error));
    }
    return mix(mean,sum,resolved);
}

// A patch of iridophores has a preferred reflection angle. Vary the
// tilt along the flank, with smaller deviations fixed to the skin.
// Return the directional part separately so that it can receive shadows.
float3 cardinalStripe(Surface in,float3 n,float3 view,float3 light,float3 h,
                      thread float3& base,thread float3& irisTint,thread float& overlap) {
    float x=in.uv.x, y=in.uv.y, seed=33.*in.tint.x;
    float2 eye=in.tint.yz;
    float2 pixel=fwidth(in.uv);
    float patch=noise3(float3(in.uv*float2(13.,5.),seed))-.5;
    float2 q=in.uv*float2(78.,21.);
    float footprint=max(pixel.x*78.,pixel.y*21.);
    float detail=1.-smoothstep(.28,.94,footprint);
    float grain=(noise3(float3(q,seed))-.5)*detail;
    float fine=(noise3(float3(q*3.7,seed+9.))-.5)*(1.-smoothstep(.25,.91,footprint*3.7));
    float edge=.031*patch+.035*grain+.016*fine;

    // The silver breast narrows near the pelvic fins. The peduncle is red
    // around its underside and right up to the roots of the caudal rays.
    float breast=smoothstep(.27,.51,x+1.45*edge);
    float belly=1.-breast*(1.-smoothstep(.068,.204,y+edge*2.6));
    float stem=1.-smoothstep(.03,.17,x+edge*.56);
    float red=(1.-smoothstep(.57,.71,x-1.45*edge))*belly
             *(1.-smoothstep(.46+.42*stem,.54+.49*stem,y+edge));
    float3 crimson=float3(.87,.103,.077)*(1.+.18*patch+.17*grain+.24*fine);
    base=mix(base,crimson,red);

    float center=.605+.082*smoothstep(.55,.76,x)+.106*smoothstep(-2.16,-.05,eye.x);
    float halfWidth=.098-.025*smoothstep(.67,.81,x);
    float across=y-center-edge*.64;
    float aa=.069+.48*pixel.y;
    float stripe=(1.-smoothstep(halfWidth-aa,halfWidth+aa,abs(across)))
                *smoothstep(.046,.153,x)*(1.-smoothstep(.814,.875,x));

    // A broken arc around the pupil, a scattering on the operculum and a
    // small cluster between the eye and upper lip. Never tint the pupil.
    float r=length(eye);
    float socket=1.-smoothstep(.94,1.10,r);
    float iris=smoothstep(.55,.64,r)*(1.-smoothstep(.89,1.04,r))
              *(.16+.78*smoothstep(-.06,.59,eye.y)+.30*smoothstep(.41,.76,-eye.y));
    float2 snout=(eye-float2(1.30,-.15))*float2(5.8,4.6);
    snout.y-=.66*snout.x;
    float cheek=exp(-1.65*abs(eye.x+1.50)-2.9*abs(eye.y+.19));
    float scatter=(.61*exp(-dot(snout,snout))+.27*cheek)*(1.-smoothstep(.94,.98,x));
    float2 pos=in.restPosition.xy;
    float px=max(length(dfdx(pos)),length(dfdy(pos)));
    // Thin the population at the margins instead of fading a solid line.
    float2 fleckPos=pos*475.;
    float fleckDetail=1.-smoothstep(.28,.94,px*475.);
    float fleck=noise3(float3(fleckPos,seed*3.))-.5;

    // The red field recedes as the blue platelets become denser. Measure
    // the transition in eye radii so it flows over the operculum to the iris.
    float margin=eye.y+.61*(1.-smoothstep(.04,.75,x));
    float footprintY=.5*fwidth(margin);
    margin+=.060*patch+.068*grain+.035*fine+.038*fleck*fleckDetail;
    float width=mix(.16,.235,smoothstep(.16,.68,x))+.07*patch;
    float span=width+footprintY;
    float cool=smoothstep(-span,span,margin);
    float reach=smoothstep(.07,.21,x)*(1.-smoothstep(-1.03,-.68,eye.x));
    overlap=4.*cool*(1.-cool)*reach*width/span;
    stripe*=mix(1.,cool,reach);
    float shade=1.-smoothstep(.08,.43+footprintY,abs(margin));
    float density=mix(max(stripe,scatter),iris*(1.-.31*shade),socket);
    float amount=density+min(1.,5.*density)*(1.54*fleck+.21*fine);
    float coverage=mix(density,smoothstep(.32,.68,amount),fleckDetail);

    // Compare the light/view bisector with the longitudinal tilt of
    // the reflectors. Do not let the bulge of the cornea steer the iris.
    float slope=dot(n,in.fishAxis)*(1.-smoothstep(.65,.79,x));
    float tilt=.52*(x-.41)+.49*slope+.16*patch+.087*grain;
    float error=dot(h,in.fishAxis)-tilt;
    float alignment=exp(-7.*error*error);
    float rise=h.y-.53-2.3*across+.17*patch+.11*grain;
    float resolved=1.-smoothstep(.055,.17,pixel.y);
    float flash=exp(-mix(35.,88.,resolved)*error*error-9.*rise*rise)
                *smoothstep(.24,.80,dot(n,h))*(.70+.30*resolved);
    float green=smoothstep(.49,.93,dot(light,h)+.14*patch+.14*grain+.16*fine+across);
    green=mix(green,.95,socket*smoothstep(.18,.71,-eye.y));
    float3 blue=mix(float3(.034,.51,.98),float3(.023,.92,.79),green);
    blue=mix(blue,float3(.023,.26,.92),.78*smoothstep(-.032,.092,across));
    float3 silver=mix(blue,float3(.96,1.,1.),.70*flash);
    float layer=.36*density+.64*coverage;
    float3 scales=blue*(.55+.17*alignment)*(1.+.19*grain+.48*fine+.83*fleck*fleckDetail);
    // A faint horizontal tint on the iris. Apply it under the pupil rim.
    irisTint=mix(float3(.32,.45,.44),scales,layer)*(1.-.49*shade);
    // The two hues lose saturation where they mingle. Keep this under
    // the scales so individual reflective flakes cross the transition.
    float3 stain=mix(crimson,blue,.36+.20*cool);
    float neutral=dot(stain,float3(.25,.55,.20));
    stain=mix(stain,float3(neutral),.68*overlap);
    base=mix(base,stain*(1.-.50*overlap),overlap);
    base=mix(base,scales,layer);
    float glints=cardinalGlints(pos*323.,px*323.,seed,pow(density,.75),error+.17*rise,fleck*fleckDetail);
    float reflection=(.10+.30*alignment+.32*flash)*(1.+.18*patch+.32*grain+.78*fine);
    float3 ice=mix(float3(.18,.77,1.),float3(.86,1.,1.),saturate(.38*glints+.30*flash));
    return (silver*reflection*layer+ice*glints)*smoothstep(.02,.5,dot(n,view));
}

// Body and caudal membrane have different UVs. Anchor the central blotch
// in their shared rest space so it stays continuous through the tail beat.
float rummyCaudalInk(float2 p) {
    float d=-p.x-.51;
    float y=p.y-.078*max(-d,0.)-.002;
    float aa=.0016+.52*fwidth(y);
    float edge=0.;
    if(d>-.09 && aa<.008)
        edge=(noise3(float3(p*216.,2.1))-.5)*(1.-smoothstep(.002,.008,aa));
    // A dense lozenge on the peduncle tapers into the median rays.
    float width=.006+.014*exp(-410.*(d-.007)*(d-.007))+.002*smoothstep(.02,.06,d);
    float axis=(1.-smoothstep(width-aa,width+aa,abs(y)+.005*edge))
              *smoothstep(-.069,-.023,d)*(1.-smoothstep(.098,.14,d));
    // Smaller dorsal and ventral spots straddle the last scales. Use
    // body coordinates on both sides of the skin / membrane seam.
    float2 q=float2((d+.013-.004*sign(y))/.021,(abs(y)-.044-.14*d)/.010);
    float r=length(q)+.32*edge;
    float blur=.16+.42*fwidth(r);
    return max(axis,.93*(1.-smoothstep(1.-blur,1.+blur,r)));
}

// u counts the intervals built by fins::membrane. Keep the two
// branches of a soft ray together near its base. Filter both the fine
// segments and the ray itself as the fish recedes.
float finRays(float ray,float v,float seed,float soft) {
    float q=ray+(.098*sin(2.17*ray+seed)+.14*sin(.39*ray))*sin(3.14159*v);
    float split=soft*.216*smoothstep(.37+.107*sin(1.4*ray+seed),.94,v);
    float width=mix(.151,.083,v)/(1.+4.63*split);
    float px=fwidth(q), aa=max(.032,.52*px);
    float dist=abs(abs(fract(q+.5)-.5)-split);
    float rib=(1.-smoothstep(width-aa,width+aa,dist))*min(1.,1.64*width/aa);
    float joint=21.*v+.47*sin(ray*2.41+seed);
    float notch=pow(.5+.5*cos(6.283185*joint),5.);
    rib*=1.-.28*soft*notch*(1.-smoothstep(.19,.58,fwidth(joint)));
    return mix(rib,.26-.11*v,smoothstep(.26,.84,px));
}

float4 rummyTail(Surface in,float ribs,float rootInk) {
    float2 p=in.restPosition.xy;
    float ray=in.uv.x, reach=in.uv.y;
    float d=-p.x-.51, y=abs(p.y-.002);
    float detail=1.-smoothstep(.25,.85,fwidth(ray));
    float grain=(noise3(float3(p*156.,in.tint.z))-.5)*detail;

    // Follow a sheaf of rays rather than stamping an oval across them.
    // The proximal white wedge is wider than the flash at the distal end.
    float streak=noise3(float3(ray*1.91,reach*3.,in.tint.z))-.5;
    float shift=.005*sin(in.tint.z+sign(p.y));
    float u=d-shift+.021*streak+.008*grain;
    float v=y-.365*d-.025;
    float width=.027+.006*sin(in.tint.z+2.*sign(p.y));
    float radius=length(float2((u-.111)/.053,(v+.005*grain)/width));
    float aa=.105+.48*fwidth(radius);
    float bar=1.-smoothstep(1.-aa,1.+aa,radius);
    float ink=max(rootInk,bar);
    float rays=1.-smoothstep(.018,.051,abs(v)+.015*streak);
    float white=(1.-smoothstep(.050,.093,u))*(1.-smoothstep(.044,.062,y-.36*d));
    white=max(white,rays*smoothstep(.125,.157,u)*(1.-smoothstep(.164,.199,u)));
    white=saturate(white*(.88+.36*grain+.46*streak+.33*ribs));
    float3 color=mix(float3(.44,.51,.48),float3(1.02,1.05,1.14),white);
    color=mix(color,float3(.028,.039,.064)*(1.+.57*grain+.48*streak),ink)+(.084-.054*ink)*ribs;
    float alpha=mix(.068+.26*ribs,.88,white);
    return float4(color,mix(alpha,.95+.08*streak,ink));
}

// Fine pigment continues across the dorsal midline and onto the nape.
// Rest-space grain stays put even where the flank UVs flatten at the crest.
float3 tetraBack(Surface in,bool cardinal,float3 base) {
    float3 p=in.restPosition;
    float px=max(length(dfdx(p)),length(dfdy(p)));
    float seed=41.*in.tint.x;
    float patch=noise3(p*63.+seed)-.5;
    float dust=(noise3(p*524.+seed*2.)-.5)*(1.-smoothstep(.29,.90,px*524.));
    float y=in.uv.y+.044*patch+.024*dust;
    float amount=smoothstep(cardinal?.64:.38,.77,y);
    float ridge=smoothstep(.78,1.,y);
    float3 back=cardinal?mix(float3(.17,.17,.19),float3(.32,.28,.20),ridge)
                        :mix(float3(.42,.51,.43),float3(.42,.47,.29),ridge);
    float seam=(1.-smoothstep(.002,.012+px,abs(p.z)))*min(1.,.012/max(px,.001));
    float pepper=smoothstep(.14,.43,dust+.23*patch);
    back*=1.+.28*patch-.27*dust-(cardinal?.40:.25)*pepper-seam*(cardinal?.25:.12);
    return mix(base,back,amount);
}

float3 rummyBody(Surface in,float3 n,float3 h,float ink,thread float3& base) {
    float x=in.uv.x,y=in.uv.y,seed=31.*in.tint.x;
    float2 pixel=fwidth(in.uv);
    float detail=1.-smoothstep(.32,.94,max(84.*pixel.x,22.*pixel.y));
    float patch=noise3(float3(in.uv*float2(26.,7.),seed))-.5;
    float grain=(noise3(float3(in.uv*float2(84.,22.),seed))-.5)*detail;
    float fleck=patch+.76*grain;
    // A pale keel below the deeper, cool flank. In the silhouette the
    // abdomen ends well before the tail, just ahead of the anal fin.
    float belly=smoothstep(.21,.46,x)*(1.-smoothstep(.66,.79,x));
    float keel=1.-smoothstep(.025,.25,y);
    float3 flanks=mix(float3(.405,.491,.433),float3(.53,.585,.518),belly);
    base=mix(flanks,float3(.82,.83,.753),keel*(.54+.46*belly));
    float flecks=0.;
    if(detail>0.)
        flecks=(noise3(in.restPosition*278.+seed)-.5)*(1.-smoothstep(.24,.95,pixel.x*278.));
    base*=1.+.19*patch+.17*grain+.23*flecks;
    base=tetraBack(in,false,base);
    // The narrow smoky trace is separate from the black caudal marking.
    // It follows the midline into a warm strip beneath the upper scale rows.
    float spine=y-.515-.092*smoothstep(.10,.58,x)+.019*patch;
    float trace=smoothstep(.016,.079,x)*(1.-smoothstep(.46,.69,x));
    float w=.013+.57*pixel.y;
    float axis=exp(-spine*spine/(w*w))*.013/w;
    float glimmer=exp(-230.*(spine-.058)*(spine-.058));
    base+=trace*glimmer*float3(.135,.106,.028);
    base*=1.-trace*(.46+.45*grain+.18*patch)*axis;
    float flank=exp(-66.*(spine+.111)*(spine+.111));
    base*=1.-.19*belly*flank*(1.+.54*patch);

    // A short spray of pigment narrows from the eye to the shoulder.
    // Resolve individual red cells on approach, then converge to their
    // average coverage long before a cell is smaller than a pixel.
    float variation=(in.tint.x-.94)*12.;
    float temple=x+.025*variation+.024*patch+.012*grain;
    float path=y-.623-.019*variation+.024*fleck;
    float spread=.021+.113*smoothstep(.51,.76,temple);
    float density=smoothstep(.485,.723,temple)*(1.-smoothstep(.32,1.27,abs(path)/spread));
    float pepper=density;
    float3 pos=in.restPosition*347.;
    float px=max(length(dfdx(pos)),length(dfdy(pos)));
    if(px<.92 && density>0. && x<.80) {
        // Two oblique fields break the pigment into irregular islands.
        // Keep the speckles fixed while the gill plate lifts.
        float3 q=float3(dot(pos,float3(.8,.48,-.36)),dot(pos,float3(-.6,.64,-.48)),
                        dot(pos,float3(0.,.6,.8)))+seed;
        float granules=.68*noise3(q)+.32*noise3(pos*1.53-seed);
        float threshold=.70-.36*density;
        float aa=.065+.126*px;
        float cells=smoothstep(threshold-aa,threshold+aa,granules);
        pepper=mix(density,cells*smoothstep(0.,.23,density),1.-smoothstep(.31,.92,px));
    }
    float face=smoothstep(.635,.774,temple+.046*fleck-.046*smoothstep(.72,.96,y));
    face*=smoothstep(.16,.50,y+.137*fleck+.43*smoothstep(.79,.955,x));
    float red=max(face,.42*density+.58*pepper);
    float3 cheek=mix(float3(.55,.046,.091),float3(.91,.088,.094),smoothstep(.68,.96,x));
    base=mix(base,cheek*(1.+.29*fleck+.17*flecks+.068*variation),red);
    float stem=1.-smoothstep(.018,.105,x);
    base=mix(base,float3(.73,.79,.76),stem*.49);
    base=mix(base,float3(.035,.038,.051),ink);

    // Broad reflected light below the lateral line with small glints
    // on the scales. Fade the fine variation as the school recedes.
    float band=y-.33+.11*n.y+.057*fleck;
    float silver=exp(-19.*band*band)*smoothstep(.03,.32,x)*(1.-smoothstep(.68,.815,x));
    float shine=smoothstep(.41,.97,dot(n,h)+.15*fleck);
    float glints=smoothstep(.13,.48,grain+.27*patch)*detail;
    float gill=smoothstep(.63,.74,x)*(1.-smoothstep(.77,.865,x))*exp(-37.*(y-.32)*(y-.32));
    return float3(.74,.86,1.)*(silver*(.095+.34*shine)*(1.-red)*(1.+.48*fleck+.68*glints)
                            +gill*(.055+.38*glints));
}

// Project the same four bars onto skin and median fins in undeformed
// body coordinates. The eye is near (.311, .062) in this space.
float angelBar(float distance,float width,float aa) {
    return 1.-smoothstep(width*.61-aa,width*1.32+aa,abs(distance));
}
float3 angelPigment(float2 p,float pigment,float2 pixel,thread float& bars) {
    float variation=(pigment-.94)*15.;
    float y=p.y, height=abs(y);
    float aa=.003+.48*(pixel.x+.55*pixel.y);
    float grain=(noise3(float3(p*86.,pigment*31.))-.5)
                *(1.-smoothstep(.005,.017,max(pixel.x,pixel.y)));
    float patch=noise3(float3(p*15.,pigment*23.))-.5;
    float x=p.x+.009*patch+.009*grain;
    float extension=max(0.,height-.22);
    float sweep=extension*(.27+.78*extension);
    float eye=angelBar(x-.311+.105*(y-.062)+1.37*(y-.062)*(y-.062),.036+.004*variation,aa);
    float shoulder=angelBar(x-.069+.12*y+.47*y*y+.52*sweep+.011*variation,
                            .036+.006*variation+.009*height,aa);
    float trunk=angelBar(x+.175+.039*y+.65*sweep-.013*variation,
                         .048-.008*variation-.023*height,aa);
    float tail=angelBar(x+.449+.08*y,.026+.003*variation,aa)*(1.-smoothstep(.085,.18,height));
    bars=max(max(eye*(1.-smoothstep(.17,.269,height)),tail),
             max(shoulder*(1.-smoothstep(.41,.66,height)),trunk*(1.-smoothstep(.49,.73,height))));
    float warm=smoothstep(.07,.38,y)*smoothstep(-.22,.22,x);
    float3 silver=mix(float3(.88,.87,.79),float3(.77,.72,.55),smoothstep(-.24,.27,y));
    silver=mix(silver,float3(.95,.62,.27),warm*(.77+.15*variation));
    float3 charcoal=float3(.069,.078,.082)*(.98+.23*variation+.26*patch);
    return mix(silver,charcoal,bars*(.89+.054*variation))*(1.+.078*patch+.105*grain);
}

// A longitudinal file of scales fans out with the depth of the flank.
// Blend relative height with rest-space height to shed rows at the narrow
// peduncle instead of squeezing every row through it. x points to the head.
float2 scaleField(Surface in, int species) {
    float x=in.uv.x, side=2.*in.uv.y-1.;
    float depth=in.restPosition.y;
    if(species==7) {
        // About 34 scales between the operculum and caudal root. The upper
        // files arch over the shoulder, the lower ones fan out to the belly.
        float u=51.*x-1.4*exp(-9.*x)+side*side*(4.6*x-.9)-.55*side;
        float v=36.*depth+side*(2.25+2.4*side*side)-.92;
        v+=1.62*(1.-smoothstep(.045,.43,x));
        v+=smoothstep(-.12,.29,side)*(2.95*smoothstep(.45,.66,x)
                                    +1.1*(1.-smoothstep(.255,.443,x)));
        float2 q=float2(u,v);
        float seed=in.tint.x*37.+(in.restPosition.z<0.?11.:0.);
        return q+float2(.56,.37)*(float2(noise3(float3(q*.50,seed)),
                                         noise3(float3(q*.32,seed+6.)))-.5);
    }
    float columns=species==6?35.:32.;
    float rows=species==6?34.:30.;
    float u=columns*x-1.95*exp(-9.*x)+1.16*smoothstep(.52,.75,x);
    float v=depth*rows+side*1.45;
    // Wrap finer scales around the back and belly, and sweep the rows
    // aft toward the tail. Low-frequency warps keep neighbouring rims aligned.
    u+=side*side*(3.6*x-.66)-.32*side;
    v+=side*side*side*1.35-.49*sin(5.2*x);
    // Near the spine, height alone compresses a whole arc into the last row.
    v+=smoothstep(.55,.98,side)*(.84-19.*abs(in.restPosition.z));
    float2 q=float2(u,v);
    float seed=in.tint.x*37.;
    return q+.43*(float2(noise3(float3(q*.42,seed)),noise3(float3(q*.36,seed+6.)))-.5);
}

// In silver angels the light breaks up within a plate. Dark centres and
// bright shoulders line up into interrupted strings across the flank.
void angelScale(float2 q,float row,float col,float edge,float y,float tilt,float roll,
                float weight,float footprint,float alignment,float seed,
                thread float3& base,thread float3& reflected) {
    float detail=weight*(1.-smoothstep(.08,.32,footprint));
    float grain=(noise3(float3(q*6.7,seed))-.5)*(1.-smoothstep(.042,.15,footprint));
    float silver=smoothstep(.10,.56,base.g);
    // Below the pectoral fin the silver breaks into oblique flecks.
    float sweep=1.-smoothstep(-6.,1.,q.y);
    float patch=noise3(float3(q*.23,seed+4.))-.5;
    float band=abs(y+.16*tilt+.24*grain+(.56*sweep+.36*patch)*(edge-.38));
    float centre=exp(-13.*band*band-6.*(edge-.38)*(edge-.38));
    float shoulder=exp(-29.*(band-.46)*(band-.46));
    float gleam=smoothstep(.49,.98,alignment+.23*roll+.36*grain);
    float3 pearl=mix(float3(.46,.86,1.),float3(1.,.90,.63),
                     saturate(.43+.033*row+.61*tilt+.65*grain));
    float broken=shoulder*saturate(.48+.81*tilt+1.12*grain+.59*patch);
    base*=1.+detail*silver*(.25*grain-.185*centre+.08*broken);
    reflected+=pearl*detail*(.055+.945*silver)*broken*(.10+.32*gleam);

    // Each canal segment follows one pored scale. The front series ends
    // above the rear bar and resumes six rows lower on the caudal peduncle.
    if((row==6. && col>=15. && col<=32.) || (row==0. && col>=1. && col<=10.)) {
        float d=y+.069*tilt+.064*(edge-.5)+.08*grain;
        float width=.17+.56*footprint;
        float lip=1.-smoothstep(0.,width,abs(d-.058));
        float groove=1.-smoothstep(0.,width+.07,abs(d+.085));
        float pore=1.-smoothstep(.012,.087+.42*footprint,length(float2(edge-.21-.09*roll,d)));
        float tube=detail*(.89+.33*tilt+.36*grain);
        base*=1.+tube*(.18*lip-.18*groove-.33*pore);
        reflected+=pearl*tube*lip*(1.-pore)*(.19+.47*gleam+.13*roll)*(.26+.74*silver);
    }
}

// Pigment collects along the exposed arc. Only parts of the neighbouring
// crescent catch light, in bronze on cardinals and blue silver on rummies.
void tetraScale(float2 q,float edge,float y,float tilt,float roll,float seed,
                float detail,float footprint,float alignment,bool cardinal,
                thread float3& base,thread float3& reflected) {
    if(detail<=0.) return;
    float dust=(noise3(float3(q*13.,seed+1.))-.5)*(1.-smoothstep(.028,.078,footprint));
    float cloud=noise3(float3(q*2.6,seed+4.))-.5;
    float grain=.65*cloud+dust;
    float arc=edge+.15*grain+.063*tilt;
    float shadow=1.-smoothstep(.01,.17+.38*footprint,arc);
    float lip=exp(-96.*(arc-.19)*(arc-.19));
    float broken=saturate(.44+.62*tilt+1.25*grain-.33*abs(y));
    float pigment=smoothstep(.13,.51,grain+.12*tilt+.21*shadow);
    base*=1.+detail*(.18*grain-.25*pigment-.10*shadow+.08*lip*broken);
    float flash=smoothstep(.41,.96,alignment+.28*roll+.19*cloud);
    float3 tint=cardinal?mix(float3(.56,.66,.85),float3(1.,.78,.44),saturate(.58+.8*tilt+cloud))
                        :float3(.59,.86,1.);
    float chips=smoothstep(.20,.48,dust-.33*cloud+.11*roll);
    float glints=cardinal?.23*lip*broken+.36*chips:.36*lip*broken+.14*chips;
    reflected+=tint*detail*glints*(.33+.68*flash);
}

// Find the foremost overlapping plate. Check the neighbouring, half-offset
// row against the curved trailing edge, leaving just one exposed crescent.
void flankScales(Surface in,int species,float gill,float attachment,float3 view,float3 h,
                 thread float3& n,thread float3& base,thread float3& reflected) {
    float2 q=scaleField(in,species);
    float2 dx=dfdx(q),dy=dfdy(q);
    float footprint=max(length(dx),length(dy));
    float weight=(1.-smoothstep(.13,.42,footprint))*(1.-attachment);
    weight*=smoothstep(.014,.087,in.uv.x)*(1.-smoothstep(-.093,.008,gill));
    float latitude=2.*in.uv.y-1.;
    float wrap=species==7?abs(latitude):max(-latitude,.91*latitude);
    weight*=smoothstep(.04,.38,dot(n,view))*(1.-smoothstep(.79,.995,wrap));
    float3 dpdx=dfdx(in.world),dpdy=dfdy(in.world);
    if(weight<=0.) return;

    float row=floor(q.y+.5), y=q.y-row;
    float curve=.79;
    float col=floor(q.x-.5*row-curve*y*y)+.5*row;
    float other=1.-abs(y);
    if(q.x-col>.5+curve*other*other) {
        row+=sign(y);
        col+=.5;
        y=q.y-row;
    }
    float edge=q.x-col-curve*y*y;
    float seed=in.tint.x*37.;
    float tilt=hash3(float3(col,row,seed))-.5;
    float roll=hash3(float3(row,col,seed+9.))-.5;
    // The visible area ends at either the next plate or the neighbouring
    // row. Blend out individual slopes within a pixel of either boundary.
    float span=min(1.,.5+curve*(1.-2.*abs(y)));
    float distance=min(edge,span-edge);
    float interior=smoothstep(.0,.033+footprint*.86,distance);
    float rim=1.-smoothstep(.0,.082+.33*footprint,distance);
    float lip=exp(-abs(edge-.14)*9.)*interior;
    float relief=weight*(1.-smoothstep(.045,.27,footprint));
    float facetWeight=weight*interior;
    base*=1.+facetWeight*(.105*tilt-.038*y)+relief*(.055*lip-.078*rim);

    // Reconstruct both tangent directions on the swimming surface. A plate
    // tilts as a unit, then curls back along its exposed posterior edge.
    float handed=sign(dx.x*dy.y-dx.y*dy.x);
    float3 along=dpdx*dy.y-dpdy*dx.y, up=dpdy*dx.x-dpdx*dy.x;
    along*=handed*rsqrt(max(dot(along,along),1e-18));
    up*=handed*rsqrt(max(dot(up,up),1e-18));
    float bend=.10*relief*interior*(1.-smoothstep(.0,.16,edge)-.54*lip);
    float3 facet=normalize(n+along*(.20*tilt*facetWeight+bend)
                            +up*((.23*roll+.093*y)*facetWeight-2.*curve*y*bend));
    n=normalize(mix(n,facet,.50));
    float sheen=pow(saturate(dot(facet,h)),29.);
    float silver=smoothstep(.12,.73,min(base.r,base.g));
    float glint=weight*(.056+.26*silver)*sheen*(.82+.88*roll*interior);
    reflected=reflected*(1.+facetWeight*(.17*roll+.12*tilt))+glint*float3(.93,.97,1.);
    if(species==7) {
        angelScale(q,row,col,edge,y,tilt,roll,weight,footprint,dot(facet,h),seed,base,reflected);
    } else {
        bool cardinal=species==5;
        float dorsal=cardinal?smoothstep(.69,.79,in.uv.y):smoothstep(.47,.67,in.uv.y);
        // Keep red shoulders, the scarlet caudal root and the blue stripe clear.
        dorsal*=1.-smoothstep(.08,.27,base.r-base.g);
        tetraScale(q,edge,y,tilt,roll,seed,relief*dorsal,footprint,dot(facet,h),cardinal,base,reflected);
        if(!cardinal) {
            // Small silvery windows low on the flank flash one scale
            // at a time as the animal turns. Anchor them in scale space.
            float ventral=1.-smoothstep(.045,.235,abs(in.uv.y-.28+.05*tilt));
            float chip=exp(-54.*(edge-.26)*(edge-.26)-11.*y*y);
            chip*=smoothstep(.08,.31,in.uv.x)*(.62+.38*lip);
            float flash=smoothstep(.26,.82,dot(facet,h)+.73*tilt-.19*roll);
            float sparkle=ventral*weight*chip*flash*smoothstep(-.25,.31,roll);
            reflected+=float3(.48,.70,1.)*sparkle*.79;
        }
    }
}

// Convert the screen derivatives of relief to a slope on the surface.
float3 weatheredNormal(float3 p,float3 n,float height) {
    float3 dx=dfdx(p),dy=dfdy(p);
    float3 a=cross(dy,n),b=cross(n,dx);
    float det=dot(dx,a);
    float3 slope=(a*dfdx(height)+b*dfdy(height))*sign(det)/max(abs(det),1e-9);
    return normalize(n-slope/max(1.,length(slope)*2.));
}

// The rear rim of the gill cover, its inset fold and the cheek share one
// distance field from the mesh. Pigment stays attached as the plate lifts.
// Return pupil coverage so the lighting pass can exclude all highlights.
float fishHead(Surface in,int m,float3 view,float3 h,float3 irisTint,float eyeBar,
              thread float3& n,thread float3& base,thread float3& reflected,
              thread float& gloss,thread float& shine) {
    float x=in.uv.x, s=in.uv.y*2.-1., g=in.surfaceDetail;
    float2 eye=in.tint.yz;
    float radius=length(eye);
    float3 p=in.restPosition*(m==7?16.:23.);
    float pixel=max(length(dfdx(p)),length(dfdy(p)));
    float detail=1.-smoothstep(.065,.25,pixel);
    float aa=min(.24,fwidth(radius)*.5);
    float seed=27.*in.tint.x;
    float patch=noise3(p*2.7+seed)-.5;
    float fleck=(noise3(p*12.+seed)-.5)*detail;
    float grain=(noise3(p*32.+seed+1.)-.5)*(1.-smoothstep(.012,.055,pixel));
    float face=smoothstep(-.024,.024,g);
    float mottling=patch+.64*fleck+.58*grain;
    base*=1.+face*(.145*mottling+.21*grain);
    float rim=exp(-abs(g)*260.);
    float extent=smoothstep(-.97,-.63,s)*(1.-smoothstep(.53,.94,s));
    float branch=g-.067-.022*s+.003*mottling;
    float cheek=smoothstep(-.89,-.53,s)*(1.-smoothstep(.06,.59,s));
    float fold=exp(-125.*abs(branch))*cheek;
    float shelf=smoothstep(-.003,.009,g)*(1.-smoothstep(.054,.136,g))*cheek;
    float edge=exp(-abs(g-.009)*123.)*extent;
    base*=1.-.34*rim*extent-.18*fold;
    // Silvery platelets interrupt the head colour under the eye. Keep the
    // red field on the rummy's shoulder, and the dark bar through the angel.
    float under=exp(-13.*pow(abs(radius-1.22),2.))*smoothstep(.0,.72,-eye.y);
    float silver=saturate(.65*shelf+.38*under+.62*edge+.32*fold);
    float flash=smoothstep(.35,.95,dot(n,h)+.31*mottling);
    float glints=detail*smoothstep(.11,.51,fleck+.63*patch+.57*grain);
    float3 pearl=mix(float3(.55,.75,.84),float3(.93,.83,.60),saturate(.42+patch+.24*n.y));
    if(m==6) {
        // Broken silver-blue arcs lie under the orbit on the lower cheek.
        float shield=under+fold+.52*shelf;
        pearl=mix(pearl,float3(.53,.73,1.),.79);
        reflected+=pearl*shield*(.044+.34*glints)*(.47+.53*flash);
    }
    float shineThrough=m==7?smoothstep(.08,.54,base.r):1.;
    reflected+=pearl*silver*(.055+.17*flash+.32*glints)*shineThrough;
    base+=pearl*silver*(.072+.15*mottling)*shineThrough;

    // The fissure ends at the jaw joint. Shade only the contact between
    // the small fleshy rims; the open gap has its own recessed surface.
    float lip=smoothstep(m==7?.958:m==6?.947:.937,1.,x);
    float d=s*6.;
    float cushion=exp(-2.4*abs(abs(d)-1.));
    float3 tissue=m==6?float3(.84,.23,.16):m==5?float3(.68,.64,.53):float3(.84,.64,.47);
    base=mix(base,tissue,lip*(.19+.25*cushion));
    base*=1.-lip*(.43*exp(-4.8*abs(d))+.13*exp(-3.*abs(d-2.2)));
    // The upper jaw ends in a lip fold below the nostril, before the orbit.
    float2 cheekLocal=eye-float2(m==7?2.34:m==6?2.02:1.58,m==7?-.36:-.55);
    float joint=cheekLocal.x-.34*eye.y-.39*cheekLocal.y*cheekLocal.y;
    float crease=exp(-abs(joint+.022*mottling)*17.-5.*cheekLocal.y*cheekLocal.y);
    base*=1.-.26*crease;
    float arc=radius-1.27-.13*eye.x-.12*mottling;
    float lowerRim=smoothstep(.30,.88,-eye.y)*(1.-smoothstep(.7,1.2,eye.x));
    base*=1.-.22*exp(-abs(arc)*18.)*lowerRim;
    reflected+=pearl*(.075+.24*glints)*exp(-abs(arc-.096)*13.)*lowerRim*shineThrough;
    // A second, narrower fold of the preopercle runs down behind the
    // eye and turns forward above the reflective edge of the throat.
    float pre=branch-.038-.075*max(-s,0.)+.009*patch;
    float line=exp(-abs(pre)*156.)*smoothstep(-.88,-.53,s)*(1.-smoothstep(.22,.56,s));
    base*=1.-.18*line;
    reflected+=pearl*line*(.032+.28*glints);
    float2 nostril=(eye-(m==7?float2(1.80,.53):m==6?float2(1.51,.18):float2(1.29,.18)));
    nostril.x+=.26*nostril.y;
    float pore=length(nostril*float2(11.,16.));
    base*=1.-.64*exp(-pore*pore);
    base+=.18*exp(-3.*abs(pore-1.25))*smoothstep(-.07,.045,-nostril.y);
    if(m!=7) {
        float2 duct=(nostril-float2(.17,.032))*float2(20.,15.);
        base*=1.-.42*exp(-dot(duct,duct));
    }
    gloss=mix(gloss,.13+.10*lip,face);
    if(radius>1.27+aa) return 0.;

    // A dark limbus, patchy radial reflectors and a narrow inner ring.
    float angle=atan2(eye.y,eye.x+1.e-7);
    float ray=sin(39.*angle+3.8*sin(9.*angle)+6.*radius+7.*mottling);
    float fibers=ray*sin(71.*angle+7.*radius)*detail;
    float3 iris;
    float dark=0.;
    if(m==7) {
        // Follow the forehead bar at the limbus. Narrow its inner edges
        // unevenly along the iris fibres, leaving a wider crescent aft.
        float variation=(in.tint.x-.94)*15.;
        float inner=1.-smoothstep(.55,.99,radius);
        float aft=smoothstep(-.24,.54,-eye.x);
        float fringe=.17*mottling+.072*fibers;
        float coverage=eyeBar+fringe-(.13+.23*aft)*inner-.084*aft;
        dark=smoothstep(.08-aa,.75+aa,coverage)*(.90+.065*variation);
        float3 copper=mix(float3(.66,.34,.115),float3(1.,.148,.056),
                          saturate(.27+aft*.74+.24*variation+.26*mottling));
        iris=mix(float3(.48,.46,.39),copper,
                 smoothstep(-.65,-.05,eye.y+.24*aft+.17*mottling+.12*variation));
    } else {
        iris=m==5?irisTint:
                  mix(float3(.54,.063,.091),float3(.88,.094,.077),smoothstep(-.65,.35,eye.y));
    }
    iris*=.88+.048*ray*detail+.068*fibers+.33*mottling+.21*grain;
    float sparkle=detail*smoothstep(.15,.43,fleck+.5*patch+grain);
    iris+=pearl*sparkle*(.06+.34*abs(eye.y));
    if(m==7) iris=mix(iris,float3(.043,.041,.038)*(1.+.55*mottling+.16*fibers),dark);
    float pupil=m==5?.55:m==6?.50:.54;
    float ring=m==7?1.35+.75*mottling+.17*fibers:1.;
    iris+=float3(.23,.21,.17)*ring*exp(-32.*abs(radius-pupil-.045));
    iris*=1.-(m==6?.50:.72)*smoothstep(.77,.99,radius+.037*patch);
    if(m==6) {
        float shade=smoothstep(.57,.97,radius+.065*fleck);
        iris*=1.-.41*shade*(1.-smoothstep(-.99,.33,eye.y));
    }
    // Keep the reflected surface light on the iris. Use the same filtered
    // edge for the black opening and the direct light in both lighting modes.
    float irisCoverage=smoothstep(pupil-.018-aa,pupil+.018+aa,radius);
    float3 sky=reflect(-view,n);
    float reflection=m==7?1.-smoothstep(.53,.94,radius):m==6?.43:1.;
    iris+=reflection*float3(.068,.079,.094)*smoothstep(.08,.70,sky.y);
    iris+=reflection*float3(.19,.22,.23)*exp(-pow(abs((sky.y-.76)/.098),2.))*(.30+.70*smoothstep(-.45,.55,sky.x));
    // Keep the centre near neutral. Pick up a little of the iris hue
    // towards the rim, without copying its bright flecks or reflections.
    float3 undertone=m==5?float3(.061,.086,.093):
                     m==6?float3(.091,.070,.066):float3(.085,.074,.066);
    float3 pupilColor=mix(float3(.066,.067,.068),undertone,
                          .26+.74*smoothstep(.22,1.,radius/pupil));
    float3 ocular=mix(pupilColor,iris,irisCoverage);
    float blend=1.-smoothstep(.96-aa,1.055+aa,radius);
    reflected*=1.-blend*(m==5?.38:1.);
    base=mix(base,ocular,blend);
    gloss=mix(gloss,m==6?.31:.54,blend);
    shine=mix(shine,92.,blend);
    return blend*(1.-irisCoverage);
}

// Value and local slope of the same cubic noise, from eight corners.
// At the scale of a pore, differencing adjacent screen pixels otherwise
// gives visible pairs of identical slopes as the camera passes a rock.
float4 mineralNoise(float3 p) {
    float3 i=floor(p), f=fract(p), t=f*f*(3.-2.*f);
    float4 a=float4(hash3(i),hash3(i+float3(0,1,0)),
                    hash3(i+float3(0,0,1)),hash3(i+float3(0,1,1)));
    float4 b=float4(hash3(i+float3(1,0,0)),hash3(i+float3(1,1,0)),
                    hash3(i+float3(1,0,1)),hash3(i+float3(1,1,1)));
    float4 x=mix(a,b,t.x), dx=b-a;
    float2 y=mix(x.xz,x.yw,t.y);
    float3 slope=float3(mix(mix(dx.x,dx.y,t.y),mix(dx.z,dx.w,t.y),t.z),
                        mix(x.y-x.x,x.w-x.z,t.z),y.y-y.x);
    return float4(mix(y.x,y.y,t.z)-.5,slope*(6.*f*(1.-f)));
}

// A pair of broken joint systems runs through each boulder. Domain warp
// and mineral variation live in stone space, not on a spherical UV seam.
float3 rockSkin(Surface in, thread float3& n, thread float& gloss) {
    float3 p=in.world;
    float2 seed=fract(in.tint.xy*float2(32.7,85.9));
    float3 q=p+float3(seed.x,seed.y,seed.x-seed.y)*11.;
    float shelter=in.uv.x;
    float aboveBed=in.uv.y;
    float footprint=max(length(dfdx(p)),length(dfdy(p)));
    float cloud=noise3(q*2.9);
    float rough=noise3(q*12.6)-.5;
    // Different orientations keep the two grain sizes from lining up.
    // Rotate each gradient back into tank space before projecting it.
    const float3x3 axes=float3x3(float3(.36,.48,-.8),float3(-.8,.6,0.),float3(.48,.64,.6));
    float4 pores=mineralNoise((axes*q)*54.)*(1.-smoothstep(.006,.020,footprint));
    float4 grains=0.;
    if(footprint<.007)
        grains=mineralNoise((q*axes)*172.)*(1.-smoothstep(.0018,.007,footprint));
    float pits=pores.x,grit=grains.x;
    float3 axis=normalize(float3(1.35*seed.x-.60,1.,seed.y-.48));
    float across=dot(q,axis)+.18*cloud+.034*rough+.009*pits;
    float shear=dot(q,float3(axis.y,-axis.x,.33))+.32*noise3(q*.93)+.039*rough;
    float beds=noise3(float3(across*12.,shear*2.7,q.z*3.1));
    // Discontinuous, tilted fracture planes. Vary the opening independently
    // of the direction to keep the cracks thin even on a nearly flat patch.
    float j=1.74*across+.37*noise3(q*1.16)+.024*pits;
    float k=1.32*shear+.51*noise3(q*1.57)+.014*pits;
    float joint=abs(j-round(j)),split=abs(k-round(k));
    float a=smoothstep(.30,.70,cloud+.33*rough);
    float b=smoothstep(.22,.58,beds-.24*rough)*(1.-smoothstep(.06,.42,joint));
    float width=.018+.012*rough+.010*pits;
    float fj=fwidth(j),fk=fwidth(k);
    float crack=max(a*(1.-smoothstep(0.,width+.55*fj,joint))*width/(width+.35*fj),
                    b*(1.-smoothstep(0.,width*.64+.55*fk,split))*width/(width+.61*fk));
    float rim=max(a*(1.-smoothstep(0.,.082,joint)),b*(1.-smoothstep(0.,.048,split)));
    float feldspar=smoothstep(.63,.89,beds+.12*rough+.15*pits);
    float up=smoothstep(.05,.97,n.y);
    float hollow=smoothstep(.05,.58,shelter);
    float tooth=.23*rough+.19*pits+.12*grit;
    float growth=smoothstep(.53,.86,.58*up+.38*cloud+tooth-.31*hollow+.19*rim);
    float film=smoothstep(.31,.86,hollow*.64+rim*.45+.30*cloud+tooth);
    float3 stone=mix(float3(.24,.236,.238),float3(.594,.565,.532),
                     saturate(.11+.39*cloud+.38*beds+.33*rough));
    stone*=float3(.76+.28*in.tint.x,.78+.22*in.tint.y,1.);
    stone+=feldspar*float3(.137,.125,.101);
    float3 algae=mix(float3(.184,.215,.098),float3(.427,.450,.216),saturate(.19+.66*cloud+.44*rough+.27*pits));
    float3 base=mix(stone,algae,.86*growth);
    base=mix(base,float3(.197,.159,.115),.47*film);
    float sand=1.-smoothstep(.0,.21,aboveBed+.084*rough+.044*pits);
    base=mix(base,float3(.48,.396,.284),sand*.51);
    base*=(1.+.25*pits+.35*grit+.16*rough)*(1.-.13*rim-.53*crack);
    float height=.028*cloud+.011*rough+.003*feldspar-.009*rim-.006*crack;
    n=weatheredNormal(p,n,height);
    float3 slope=(pores.yzw*axes)*(.004*54.)+(axes*grains.yzw)*(.0011*172.);
    n=normalize(n-(slope-n*dot(slope,n)));
    gloss=mix(.049,.019,growth)*(1.-.80*crack);
    return base;
}

// The sweep supplies coordinates across and along the fibres. Varying their
// spacing around a fork keeps a split attached to the ridge underneath it.
float3 driftwood(float3 p, float3 section, float2 uv, thread float3& n) {
    float3 wood=float3(section.xy,uv.x*.095);
    float2 warp=float2(noise3(wood*12.),noise3(wood*15.+13.))-.5;
    wood.xy+=warp*.045+.008*(noise3(wood*42.)-.5);
    float stepSize=max(length(dfdx(wood)),length(dfdy(wood)));
    float fine=1.-smoothstep(.001,.005,stepSize);
    float figure=noise3(wood*26.);
    float fib=mix(.5,noise3(wood*float3(104.,104.,72.)),1.-smoothstep(.004,.013,stepSize));
    float strands=(noise3(wood*float3(264.,264.,146.))-.5)*fine;
    // Interrupt the longitudinal fibres with patches of worn grain and
    // small pits. Accumulated deposits soften the edges on the upper face.
    float footprint=max(length(dfdx(p)),length(dfdy(p)));
    float grit=(noise3(p*178.)-.5)*(1.-smoothstep(.002,.008,footprint));
    float pits=(noise3(p*53.)-.5)*(1.-smoothstep(.007,.023,footprint));
    float stain=.60*noise3(p*4.5)+.40*noise3(p*17.)+.39*pits+.24*grit;
    float scar=1.-smoothstep(.14,.35,figure+.29*(fib-.5)+.19*strands+.22*pits);
    float wear=smoothstep(.27,.79,.38*figure+.22*fib+.40*stain);
    float3 base=mix(float3(.218,.137,.089),float3(.49,.354,.225),wear);
    base*=.84+.32*fib+.51*strands+.40*grit+.27*pits;
    base*=1.-.36*scar-.32*uv.y;
    float moss=smoothstep(.52,.86,stain+.18*n.y-.09*wear);
    base=mix(base,float3(.291,.306,.178)*(.61+.71*fib+.51*grit),moss*.71);
    if(section.z>.5) {
        float rings=length(wood.xy)*186.+4.*figure;
        base=float3(.49,.316,.181)*(.69+.27*stain+.12*sin(rings)+.24*fib+.31*grit-.32*scar);
    }
    // Surface gradient of the finer weathering, in world units.
    float height=.005*figure+.0026*fib+.0009*strands-.0025*scar+.004*pits+.0013*grit;
    n=weatheredNormal(p,n,height);
    return base;
}

// Thin leaves transmit coloured sunlight. Keep the depth surface intact
// even with a stack of blades between the camera and a shaded stem.
float3 leafPigment(Surface in,int kind,thread float& transmission) {
    float u=2.*in.uv.x-1.,v=in.uv.y;
    float age=in.tint.x,seed=leafSeed(in.tint.y);
    float shoot=1.-smoothstep(.04,.48,age),old=smoothstep(.58,.98,age);
    float edge=smoothstep(.73,1.,abs(u));
    // Broad colour changes run along the blade, independent of its world
    // size. Both faces share these pigment clouds as the leaf turns.
    float field=noise3(float3(.88*u+.7*v,(kind==3?5.8:2.65)*v,37.*seed)+seed*7.);
    float wash=smoothstep(.14,.86,field);
    float3 rest=in.restPosition;
    float mottle=noise3(rest*11.7+seed*31.);
    // Fine freckles only resolve up close. Anchor all scales of pigment
    // to the unbent surface so they never slide through a moving blade.
    float footprint=max(length(dfdx(rest)),length(dfdy(rest)));
    float coarse=.5,fleck=0.;
    if(footprint<.028) {
        coarse=mix(noise3(rest*45.+seed),.5,smoothstep(.008,.028,footprint));
        if(footprint<.007)
            fleck=(noise3(rest*193.)-.5)*(1.-smoothstep(.002,.007,footprint));
    }
    float mid=filteredMidrib(u);
    float vein=kind==3 ? u*21.+v*2. : (v-.19*abs(u)-.094*u*u)*(kind==4?82.:49.)+1.85*mottle;
    float rib=filteredLeafRibs(vein)*(1.-.64*abs(u));
    float amber=old*smoothstep(.43,.88,.32*mottle+.27*coarse+.39*v+.16*edge+.17*fleck);
    float3 mature=kind==4?float3(.108,.315,.145):float3(.164,.389,.164);
    if(kind==3 && in.tint.y>1.5) mature=float3(.226,.449,.115);
    if(kind==12) mature=float3(.205,.422,.127);
    // Between the folded lime tip and the dense blue-green outer
    // leaves, keep a range of middle ages even in a single crown.
    float youth=saturate(1.-age+.27*(seed-.5)+.23*(wash-.5));
    float3 deep=kind==4?float3(.060,.235,.115):float3(.088,.272,.129);
    float3 base=mix(deep,mature,smoothstep(.04,.63,youth));
    base=mix(base,float3(.363,.555,.214),.80*smoothstep(.49,1.,youth));
    base=mix(base,float3(.42,.335,.090),.72*amber);
    bool red=in.tint.y < -1.5;
    if(red) {
        // The shaded pairs stay wine-red. New, thinner blades are scarlet.
        float flush=saturate(.19+.52*shoot+.26*v+.38*(mottle-.5)+.24*(seed-.5));
        base=mix(float3(.48,.047,.087),float3(.89,.133,.154),flush);
        base=mix(base,float3(.38,.05,.092),.52*amber);
        base.g+=.049*shoot*(.33+.67*mottle);
        base.b+=.038*seed*(1.-old);
    } else if(in.tint.y<0.) {
        // Repens: sunlight is integrated over a whole blade at planting.
        // Red develops at the margins and tip first. Keep green around
        // the midrib on leaves where the red flush is just starting.
        float sun=1.-age+.15*(seed-.5)+.12*(mottle-.5)+.08*(coarse-.5);
        float flush=smoothstep(.50,.76,sun+.14*(v-.55)+.074*edge-.05*mid);
        float3 green=mix(float3(.105,.342,.118),float3(.324,.585,.121),saturate(sun+.19*v));
        float3 ruby=mix(float3(.59,.077,.146),float3(.855,.202,.248),saturate(.69*shoot+.28*v));
        base=mix(green,ruby,flush);
        base+=float3(.024,.041,.052)*(4.*flush*(1.-flush));
    }
    float specks=old*smoothstep(.69,.92,.61*coarse+.31*mottle+.40*fleck+.14*edge);
    base*=.62+.18*mottle+.16*coarse+.15*seed+.16*v+.16*fleck-.42*specks;
    float area=(kind==4?.42:.30)*(wash-.5);
    base*=1.+area*(in.tint.y<0.?float3(.68,.76,.77):float3(1.28,.86,.38));
    float3 ribs=red ? float3(.16,.08,.059) : float3(.148,.163,.057);
    base+=ribs*(mid+.47*rib+.19*edge);
    // Thin margins pass more direct light, but cannot outline a shaded
    // leaf. The bloom pass spreads only the brightest of these reflections.
    float rim=edge*smoothstep(.1,.6,v)*(.65+.35*wash);
    transmission=(.36+.29*shoot+.49*rim+.15*v-.14*old+.11*area)
        *(1.-.66*mid-.34*rib)*(1.-.57*specks)*smoothstep(.0,.46,v);
    return base;
}

float3 sandColor(float patch) {
    return mix(float3(.45,.405,.296),float3(.81,.754,.59),patch);
}
float3 whiteSand(float3 color) {
    return mix(color,float3(dot(color,float3(.31,.54,.15))),.44);
}

// Broken dust line just above the drift. Upward-facing ledges catch more
// grains. Filter out the smallest grains before they become moving specks.
void settledDust(float3 p,float height,float scale,bool white,thread float3& base,
                 thread float3& n,thread float& gloss) {
    float pixel=max(length(dfdx(p)),length(dfdy(p)));
    float depth=height/scale;
    if(depth>=2.) return;
    float patch=noise3(p*17.);
    float clump=mix(.5,noise3(p*65.),1.-smoothstep(.007,.023,pixel));
    float grit=mix(.5,noise3(p*182.),1.-smoothstep(.002,.008,pixel));
    float dust=1.-smoothstep(.0,.80,depth+.88*(patch-.5)+.62*(clump-.5)+.54*(grit-.5));
    float ledge=smoothstep(-.12,.9,n.y);
    float grains=smoothstep(.60,.86,grit+.34*(clump-.5))*(1.-smoothstep(.3,1.45,depth));
    float amount=saturate(dust*(.54+.41*ledge)+grains*.75);
    float3 sand=sandColor(fbm(p*1.64));
    base=mix(base,(white?whiteSand(sand):sand)*(.59+.65*grit),amount);
    base*=.82+.18*smoothstep(.0,1.63,depth+.57*(patch-.5));
    n=normalize(mix(n,float3(0.,1.,0.),amount*.68));
    gloss*=1.-amount;
}

// Approximate how much light reaches the far side of a tetra. The shadow
// map gives the entry surface along the lamp ray. Filter transmittance, not
// depth: a nearby leaf or a gap beside the fish must not move that surface.
float tissueLight(float3 p,constant Frame& f,depth2d<float> shadow) {
    float3 q=lightClip(p,f);
    int2 size=int2(shadow.get_width(),shadow.get_height());
    float2 texel=(q.xy*float2(.5,-.5)+.5)*float2(size)-.5;
    int2 center=int2(floor(texel+.5));
    float2 d=texel-float2(center);
    float2 w[3]={.5*(.5-d)*(.5-d),.75-d*d,.5*(.5+d)*(.5+d)};
    float reach=0.;
    for(int y=0;y<3;y++) for(int x=0;x<3;x++) {
        uint2 uv=uint2(clamp(center+int2(x,y)-1,int2(0),size-1));
        float path=max(0.,(q.z-shadow.read(uv))*lightDepthRange);
        reach+=w[x].x*w[y].y*exp(-20.*path);
    }
    return reach;
}

// Scatter just the diffuse light, before the scales and cornea reflect it.
float3 tetraDiffuse(float3 base,float3 diffuse,float3 transmitted,float3 ambient,
                    float ndl,float back,float grazing,float width) {
    float thin=exp(-32.*width);
    float wrap=(1.-smoothstep(-.25,.70,ndl))*(.16+.39*thin+.37*back*back);
    float3 filtered=mix(saturate(base),sqrt(saturate(base)),.64);
    filtered=mix(filtered,float3(1.,.94,.84),.08+.24*thin);
    float3 bounce=ambient*(.62+.38*filtered);
    float3 body=mix(diffuse,bounce,.05+.22*thin+.13*grazing*grazing);
    return body+filtered*transmitted*wrap;
}

// The rounded cap and the web use different UVs, normals and render passes.
// Give both the same optical thickness and lighting across their intersection.
// Follow the buried rays from fins::caudal, even on the last rings of the body.
constant float tailRootExtent=.066+.006; // End of fade plus the longest ray extension.
float4 tetraTailRoot(float2 p,bool rummy,float ink,float scale,float3 ambient,
                     float3 fill,float3 transmitted,float back) {
    float d=-p.x-.51, y=p.y-.001;
    float ray=9.*y/max(.034,.034+(rummy?.445:.55)*(d+.03));
    float detail=1.-smoothstep(.15,.64,fwidth(ray));
    float outwards=d+8.*y*y;
    if(d<=-.057 || outwards>=tailRootExtent) return 0.;
    float ribs=cos(6.283185*ray+.4*sin(2.7*ray))*detail;
    float join=smoothstep(-.057,-.007,d)*(1.-smoothstep(.022,.066,outwards-.006*ribs));
    float spread=smoothstep(-.03,.045,d);
    float3 pigment=rummy?mix(float3(.59,.69,.63),float3(1.02,1.04,1.10),spread):float3(.84,.103,.074);
    pigment*=1.+(.14*ribs+.05*detail*sin(2.45*ray))*spread;
    float slope=.14+.13*clamp(y/.046,-1.,1.);
    float3 diffuse=pigment*(fill+slope*transmitted);
    float width=mix(.021,.009,spread)*scale;
    float3 lit=tetraDiffuse(pigment,diffuse,transmitted,ambient,slope,back,.2,width);
    float3 dark=float3(.035,.038,.051)*(fill+.29*transmitted);
    return float4(mix(lit,dark,ink),join);
}

// The plant guide keeps the normal visibility and lighting of real leaves.
// Suppress colour elsewhere, including foreground animals and the mirror.
float3 guideBackground(float3 color) {
    return dot(color,float3(.25,.64,.11))*float3(.38,.46,.51);
}
int guidePlant(int material,float pigment) {
    if(material==3) return pigment>1.5 ? AquaTenellus : AquaRibbon;
    if(material==4) return AquaSword;
    if(material==12) return pigment < -1.5 ? AquaSuperRed : pigment<0. ? AquaRepens : AquaBacopa;
    return AquaNoPlant;
}

#ifdef HABITAT_PROBES
#define AMBIENT_TEXTURE texture3d<half> ambientField [[texture(12)]],
#define AMBIENT_PASS ,ambientField
#define AMBIENT_PARAM texture3d<half> ambientField,
float4 tankHemisphere(texture3d<half> field,float3 p,float side){
    constexpr sampler sampleField(address::clamp_to_edge,filter::linear);
    float3 dims=float3(field.get_width(),field.get_height(),field.get_depth()/6);
    float3 uv=(p+float3(11.5,1.5,9.5))/dims;
    uv.z=(clamp(uv.z,.5/dims.z,1.-.5/dims.z)+side)/6.;
    return float4(field.sample(sampleField,uv,level(0.)));
}
float3 tankBounce(texture3d<half> field,float3 p,float3 n){
    float3 w=n*n;
    float4 colour=w.x*tankHemisphere(field,p,n.x<0.?1.:0.)+
                  w.y*tankHemisphere(field,p,n.y<0.?3.:2.)+
                  w.z*tankHemisphere(field,p,n.z<0.?5.:4.);
    return colour.rgb-.32*colour.a;
}
#else
#define AMBIENT_TEXTURE
#define AMBIENT_PASS
#define AMBIENT_PARAM
#endif

template<bool thinPass>
float4 habitatColor(Surface in, constant Frame& f, constant AquaWaves& waves,
                    depth2d<float> shadow, texture3d<half> volume, texture3d<half> canopy, AMBIENT_PARAM
                    float2 pigment=0.,float screenVisibility=1.,float2 bed=0.) {
    float3 p=in.world, n=normalize(in.normal+float3(0.,.000001,0.));
    float3 view=normalize(f.eyeTime.xyz-p), l=f.light.xyz, h=normalize(view+l);
    int m=int(in.material+.5);
    float2 uv=in.uv;
    float t=f.eyeTime.w;
    float3 base;
    float3 reflectedScales=0.;
    float pupilCoverage=0.;
    bool rummy=m==6 || (m==8 && in.tint.x==6. && in.tint.y==1.);
    float ink=rummy?rummyCaudalInk(in.restPosition.xy):0.;
    float overlap=0.;
    float gloss=0.,shine=24., ambientOcclusion=1., shellAlpha=1.;
    float transmission=0.;
    bool white=whiteLight(f);
    bool leaf=m==3||m==4||m==12, fin=m==8;
    bool median=fin && in.tint.x==7. && in.tint.y==0.;
    float attachment=0.;
    if((leaf||fin)&&dot(n,view)<0.)n=-n;
    
    if(m==0 || m==10) {
        float patch=fbm(p*1.64);
        float3 sand=sandColor(patch);
        float footprint=max(length(dfdx(p)),length(dfdy(p)));
        base=sand;
        if(m==0) {
            // Dark and pale mineral flecks become a uniform tint when the
            // long axis of a projected pixel spans several grains.
            float detail=1.-smoothstep(.001,.0048,footprint);
            if(detail>0.) {
                float2 q=p.xz*246.;
                float2 r=float2(.8*q.x+.6*q.y,.8*q.y-.6*q.x);
                float grain=.56*noise3(float3(r,11.2))+.44*noise3(float3(q*1.68,4.1));
                float dark=1.-smoothstep(.17,.305,grain);
                float pale=smoothstep(.69,.83,grain);
                base+=detail*(pale*float3(.165,.16,.143)-dark*float3(.185,.173,.14));
            }
        } else {
            // Mineral grains and the dust line stay fixed as the caustics pass.
            float3 q=p+uv.y*float3(3.4,8.3,7.1);
            float fleck=(noise3(q*94.)-.5)*(1.-smoothstep(.003,.012,footprint));
            float vein=noise3(q*float3(36.,68.,23.))-.5;
            float3 mineral=in.tint*(.92+.18*patch+.45*vein+.37*fleck);
            mineral+=float3(.14,.13,.12)*smoothstep(.31,.5,vein+.19*fleck);
            float dust=1.-smoothstep(.0,.014,uv.x+.007*fleck+.005*vein);
            base=mix(mineral,sand,.36*dust)*(1.-.25*dust);
            gloss=.027*(1.-dust);
        }
        if(white) base=whiteSand(base);
        base*=filteredSandGrain(p);
        if(m==0 && in.tint.x<1.) {
            float rim=(1.-in.tint.x)*(.50+smoothstep(.20,.80,noise3(p*11.)));
            float grit=mix(.5,noise3(p*132.),1.-smoothstep(.003,.012,footprint));
            float debris=noise3(p*35.)+.32*(grit-.5);
            base*=1.-rim*(.18+.31*debris-.24*grit);
            base*=mix(float3(1.),float3(1.,.964,.90),rim);
        }
        float banks=min(length(p.xz-float2(-3.4,.1)),length(p.xz-float2(3.8,.16)));
        ambientOcclusion=mix(.59,1.,smoothstep(.63,2.8,banks));
    } else if(m==1) {
        base=rockSkin(in,n,gloss);
        settledDust(p,uv.y,.062,white,base,n,gloss);
        ambientOcclusion=.74+.26*smoothstep(-.12,.68,p.y);
    } else if(m==2) {
        base=driftwood(p,in.tint,uv,n);
        gloss=.028;
        settledDust(p,in.surfaceDetail,.023,white,base,n,gloss);
    } else if(leaf) {
        base=leafPigment(in,m,transmission);
        if(white) {
            // Separate the ruby stems from the green blades. Let pale
            // new growth and the amber edges of aging leaves survive.
            if(in.tint.y < -1.5) base*=float3(1.04,.97,1.);
            else if(in.tint.y<0.) base*=float3(1.04,1.06,1.03);
            else {
                float green=smoothstep(.0,.14,base.g-base.r);
                float lime=smoothstep(.18,.88,leafSeed(in.tint.y)*.56+.41*in.uv.y+.26*(1.-in.tint.x));
                float3 blade=mix(float3(.95,1.19,1.09),float3(1.38,1.32,.87),lime);
                base*=mix(float3(1.09,1.02,.97),blade,green);
            }
        }
        ambientOcclusion=(.61+.39*smoothstep(-.16,1.,p.y))*(.57+.43*smoothstep(0.,.59,uv.y));
        gloss=.066;shine=36.;
    } else if(m==11){base=in.tint;
    } else if(m==5||m==6||m==7) {
        float x=uv.x,y=uv.y;
        float3 irisTint=0.;
        float eyeBar=0.;
        if(m==5) {
            base=tetraBack(in,true,mix(float3(.85,.80,.66),float3(.51,.57,.47),y));
            reflectedScales=cardinalStripe(in,n,view,l,h,base,irisTint,overlap);
        } else if(m==6) {
            reflectedScales=rummyBody(in,n,h,ink,base);
        } else {
            base=angelPigment(in.restPosition.xy,in.tint.x,fwidth(in.restPosition.xy),eyeBar);
            // Ease the flank into the flat membrane instead of leaving a
            // bright, rounded rim at the attachment.
            attachment=smoothstep(.245,.475,abs(y-.5))*smoothstep(.045,.105,x)
                      *(1.-smoothstep(.62,.73,x));
        }

        base*=mix(float3(in.tint.x,1.,1.)*.963,float3(1.),attachment);
        flankScales(in,m,in.surfaceDetail,attachment,view,h,n,base,reflectedScales);
        gloss=m==5?.30:.22;
        shine=25.;
        if(x>.58) pupilCoverage=fishHead(in,m,view,h,irisTint,eyeBar,n,base,reflectedScales,gloss,shine);
    } else if(m==9) {
        base=in.tint; gloss=.018;
    } else if(m==14) {
        float3 local=in.restPosition*830.;
        float detail=1.-smoothstep(.25,1.,max(length(dfdx(local)),length(dfdy(local))));
        float grain=(noise3(local)-.5)*detail;
        float margin=1.-smoothstep(.0,.19,uv.x+.04*grain);
        base=in.tint*(1.+.32*grain)+float3(.085,.056,.029)*margin;
        gloss=.54*smoothstep(0.,.25,dot(n,l)); shine=86.;
    } else if(m==20) {
        base=mix(float3(.56,.22,.065),float3(.96,.62,.23),noise3(float3(uv*19.,.5)))*in.tint;
    } else if(m==21) {
        float crumb=noise3(in.restPosition*4.3+uv.x);
        base=mix(float3(.55,.245,.082),in.tint,crumb);
        gloss=.027;
    } else if(m==26) {
        base=in.tint; gloss=.045; shine=16.;
    } else if(m==22) {
        float angle=uv.x*6.2831853;
        float lobules=noise3(float3(cos(angle)*2.8,sin(angle)*2.8,uv.y*7.));
        base=in.tint*(.80+.42*lobules);
        // Light diffuses within tissue; avoid a hard specular surface inside the shell.
        base+=float3(.075,.069,.042);
    } else if(m==13) {
        // Pigment follows the shell, independently of the world-space light.
        float x=uv.x, height=sin(uv.y*6.2831853);
        float grain=noise3(float3(x*75.,height*10.,in.tint.x*25.));
        float plate=x/.56*6.+.25*height;
        float segments=in.surfaceDetail; // Interpolated relief at the curved plate margins.
        float back=smoothstep(.82,.99,height);
        base=mix(float3(.58,.58,.43),float3(.80,.77,.57),back+.09*grain);
        float muscle=smoothstep(.04,.18,x)*(1.-smoothstep(.46,.65,x))*
                     (.50+.50*cos(plate*6.2831853-.9*height));
        base=mix(base,float3(.79,.775,.666),.30*muscle);
        base=mix(base,float3(.37,.32,.21),segments*.58);
        base*=.89+.16*grain;
        gloss=.32;shine=44.;
        float rim=pow(1.-abs(dot(n,view)),2.);
        shellAlpha=clamp(.23+.34*rim+.16*segments+.20*back+.20*muscle,0.,.97);
        float blade=smoothstep(.90,1.045,x);
        base=mix(base,float3(.76,.76,.63),blade);
        shellAlpha=mix(shellAlpha,.16+.22*rim,blade);
        gloss=mix(gloss,.10,blade);
    } else if(m==23 || m==24) {
        float facing=saturate(dot(n,view));
        float rim=pow(1.-facing,2.);
        float thickness=saturate(in.surfaceDetail/.026);
        float grain=noise3(in.restPosition*37.);
        bool stalk=m==23;
        float core=thickness*(.55+.45*facing);
        base=mix(float3(.79,.80,.68),float3(.48,.47,.32),core*(.62+.28*grain));
        shellAlpha=(stalk?.21:.13)+(stalk?.35:.27)*core+.22*rim;
        if(stalk) {
            // Keep a narrow translucent lip around the exposed cornea.
            float lip=smoothstep(.66,.97,uv.x);
            float2 specks=limbFlecks(in.restPosition,.38+.27*lip);
            base=mix(base,float3(.76,.59,.34),.66*specks.x);
            base=mix(base,float3(.33,.22,.14),.68*specks.y);
            shellAlpha+=.16*lip+.13*(specks.x+specks.y);
        }
        gloss=.075+.055*rim;
        shine=34.;
    } else if(thinPass && m>=15 && m<=17) {
        // One optical layer represents the entire cross section of a closed tube.
        // Its far wall must not double the absorption on every camera angle.
        float facing=dot(n,view);
        float rim=pow(1.-saturate(facing),2.);
        bool antenna=m==15;
        float thickness=antenna ? 1.-.74*uv.y : saturate(in.surfaceDetail/.011);
        float joint=antenna ? 0. : 1.-smoothstep(.02,.12,abs(uv.y-round(uv.y)));
        float core=thickness*sqrt(saturate(facing));
        float edgeWidth=max(.025,fwidth(facing));
        float strand=smoothstep(.94-edgeWidth,.99+edgeWidth,facing)*thickness;
        float pigment=saturate(.50*core+.31*joint+.31*strand);
        base=mix(float3(.83,.85,.77),float3(.40,.38,.29),pigment);
        // Fine antennae pick up a line of light; limb shafts have a denser core,
        // clearer tips and a little more tissue at the articulations.
        shellAlpha=antenna ? .27+.14*core+.20*rim : .17+.22*core+.13*joint+.26*rim;
        shellAlpha+=.12*strand;
        gloss=.064+.085*rim;
        shine=38.;
    } else if(thinPass && m==25) {
        float facing=dot(n,view);
        if(facing<=0.) discard_fragment();
        float rim=1.-facing;
        float jaw=step(3.5,in.tint.z);
        base=mix(float3(.73,.69,.51),float3(.43,.33,.19),.18+.56*jaw+.12*uv.x);
        float brush=step(1.5,in.tint.z)*(1.-jaw);
        base=mix(base,float3(.67,.52,.30),.22*brush*uv.x);
        shellAlpha=.32+.22*rim*rim+.31*jaw+.12*uv.y+.08*brush*uv.x;
        gloss=.06; shine=28.;
    } else if(m==18) {
        float edge=abs(2.*uv.x-1.);
        float fringe=smoothstep(.46,.95,edge)*smoothstep(.08,.32,in.surfaceDetail);
        float lines=(uv.y-.11*edge)*19.;
        float contrast=1.-smoothstep(.22,.85,fwidth(lines));
        float hairs=.50+.50*cos(6.2831853*lines)*contrast;
        float rim=pow(1.-abs(dot(n,view)),2.);
        float rachis=exp(-edge*edge*125.);
        base=mix(float3(.53,.58,.46),float3(.87,.86,.66),.28*rachis+.42*rim+.16*hairs);
        shellAlpha=mix(.32+.21*rachis+.13*rim,.07+.29*hairs,fringe)*(1.-smoothstep(.88,1.,edge)*.75);
        if(dot(n,view)<0.)n=-n;
        gloss=.065;shine=28.;
    } else if(m==19) {
        float tip=exp(-pow((uv.y-.81)/.10,2.)-pow((uv.x-.56)/.25,2.));
        float ribs=pow(.5+.5*cos(uv.x*35.),6.);
        base=mix(in.tint+float3(.085*ribs),float3(.24,.255,.19),tip*.84);
        shellAlpha=.52+.14*ribs+.20*tip;
    } else if(thinPass && fin && in.tint.y==5.) {
        // The fleshy adipose has a clear rim, with no supporting rays.
        base=mix(float3(.47,.49,.36),float3(.77,.78,.65),uv.y);
        gloss=.26;
        shellAlpha=.47-.32*uv.y;
    } else if(thinPass && fin && in.tint.y!=2.) {
        bool caudal=in.tint.y==1., angel=in.tint.x==7.;
        float ray=uv.x, reach=uv.y;
        float edge=caudal?min(ray,18.-ray):ray;
        float soft=median?smoothstep(10.,13.,ray):smoothstep(.0,1.,edge);
        float ribs=finRays(ray,reach,in.tint.z,soft);
        float leading=1.-smoothstep(.02,.31,edge);
        float rim=smoothstep(.968,1.,reach);
        float root=1.-smoothstep(.07,.43,reach);
        float sheen=pow(1.-saturate(dot(n,view)),3.);
        float grain=noise3(float3(ray*1.61,reach*3.,in.tint.z))-.5;
        float strength=max(ribs*(.92-.25*reach+.34*grain),leading);
        // Delicate folds catch light between adjacent rays.
        float fold=sin(ray*6.283185+.41*sin(ray*2.3)+reach*2.1);
        fold*=1.-smoothstep(.16,.55,fwidth(ray));
        float pearl=fold*.074+.095*grain;
        gloss=.18+.56*strength+.19*rim;
        shine=36.;
        if(median) {
            float bars;
            base=angelPigment(in.restPosition.xy,in.tint.z,fwidth(in.restPosition.xy),bars);
            float exposed=smoothstep(.0,.19,in.surfaceDetail);
            attachment=1.-exposed;
            float3 web=mix(float3(.55,.47,.4),float3(.87,.755,.58),strength);
            web*=1.+pearl+.17*grain;
            base=mix(base,web,exposed*(1.-.84*bars));
            float alpha=.32+.28*strength+.065*rim+.12*sheen+.14*grain;
            shellAlpha=mix(.995,alpha,exposed*(1.-.87*bars));
        } else if(caudal && in.tint.x==6.) {
            float4 tail=rummyTail(in,strength,ink);
            base=tail.rgb;
            shellAlpha=tail.a;
            gloss*=.61;
        } else {
            float3 web=angel?float3(.63,.54,.47):float3(.63,.68,.62);
            float3 bone=angel?float3(.89,.735,.55):float3(.91,.875,.69);
            base=mix(web,bone,.73*strength+.15*root)*(1.+pearl);
            float coverage=angel?.315:.172;
            shellAlpha=coverage+.13*sheen+.28*strength+.082*rim+.22*root+.13*grain;
            if(angel) {
                // Muted broken crossbands through the broad caudal fan.
                float arc=-in.restPosition.x*21.+abs(in.restPosition.y)*5.4+.36*grain;
                float band=pow(.5+.5*cos(6.283185*arc),3.)*(1.-smoothstep(.2,.6,fwidth(arc)));
                base*=1.-float3(.28,.34,.37)*band;
                shellAlpha+=.16*band;
            } else if(caudal) {
                // Red follows the fin rays for a short distance beyond
                // the peduncle. Both lobes remain clear at their tips.
                float y=in.restPosition.y+.003;
                float red=(1.-smoothstep(.039,.070,abs(y)))*
                          (1.-smoothstep(.19,.46,reach-.085*strength+.11*grain));
                base=mix(base,float3(.65,.084,.055)*(1.+.26*grain+.11*strength),red);
                shellAlpha=mix(shellAlpha,.92,red);
            }
        }
        // Thin membranes still receive light from the opposite side
        // beneath the belly, away from the direct reflection.
        if(!caudal && !angel) base+=float3(.13,.15,.16);
        shellAlpha=saturate(shellAlpha);
    } else if(thinPass && fin) {
        float u=uv.x, reach=uv.y;
        float ray=(in.tint.x==7.?13.:10.)*(u+.024*sin(3.14159*u));
        ray+=.058*sin(ray*2.27+in.tint.z)*reach;
        // Soft rays branch distally. Preserve the total width as the
        // two daughters separate, then fade to their subpixel average.
        float footprint=fwidth(ray), d=abs(fract(ray+.5)-.5);
        float fork=.20*smoothstep(.46+.10*sin(1.8*ray),.93,reach)*smoothstep(.5,1.,ray);
        float width=(.155-.073*reach)/(1.+5.*fork);
        float feather=max(.48*footprint,.035);
        float band=1.-smoothstep(width-feather,width+feather,abs(d-fork));
        band*=min(1.,1.7*width/feather);
        band=mix(band,.30-.145*reach,smoothstep(.27,.85,footprint));
        float leading=1.-smoothstep(.006,.052,u);
        float rim=smoothstep(.966,1.,reach);
        float root=1.-smoothstep(.0,.3,reach);
        float ribs=max(leading,band*(1.-.48*smoothstep(.69,1.,reach)));
        float glancing=pow(1.-saturate(dot(n,view)),3.);
        base=mix(float3(.46,.55,.49),float3(.86,.815,.64),.78*ribs+.18*root);
        gloss=.19+.50*ribs+.32*rim;
        shine=35.;
        shellAlpha=.14+.12*glancing+.33*ribs+.11*rim+.25*root;
    } else if(fin && in.tint.y==3.) {
        float blade=1.-smoothstep(.08,.44,uv.y);
        float pale=.5+.5*cos(6.283185*uv.x);
        base=mix(float3(1.03,1.01,.94),float3(.105,.105,.095),blade*(1.-smoothstep(.20,.73,pale)));
        gloss=.32;
        shine=18.;
    } else { base=in.tint; gloss=.18; }
    if(thinPass && m>=15 && m<=18) {
        float density;
        if(m==15) {
            // The antennal base is speckled; most of the whip is clear.
            density=.10+.68*(1.-smoothstep(.025,.48,uv.y));
        } else if(m==18) {
            // The swimmeret stalk and midrib may carry grains; its setae stay fine.
            float axis=1.-smoothstep(.14,.70,abs(2.*uv.x-1.));
            density=.32*axis*(1.-smoothstep(.20,.77,in.surfaceDetail));
        } else {
            float station=uv.y, distal=m==16 ? 3. : 4.;
            float joint=clamp(round(station),1.,2.);
            float offset=station-joint;
            float collar=1.-smoothstep(.035,.19,abs(offset+.026));
            density=(m==16 ? .24+.72*collar : .19+.59*collar)
                    *(1.-.83*smoothstep(distal-.82,distal,station));
        }
        float2 flecks=limbFlecks(in.restPosition,density);
        if(m!=18 && dot(n,view)<=0.) discard_fragment();
        float warm=.76*flecks.x, brown=.73*flecks.y;
        base=mix(base,float3(.71,.48,.20),warm);
        base=mix(base,float3(.35,.195,.092),brown);
        shellAlpha+=(1.-shellAlpha)*(1.-(1.-.80*warm)*(1.-.85*brown));
    }
    if(m==13 || m==19 || m==23 || m==24) {
        float2 cover=saturate(pigment);
        float3 dark=mix(float3(.55,.29,.17),float3(.37,.155,.092),cover.x);
        base=mix(base,float3(.79,.641,.48),cover.y);
        base=mix(base,dark,cover.x);
        shellAlpha+=(1.-shellAlpha)*.83*cover.y;
        shellAlpha=clamp(shellAlpha+.66*cover.x,0.,.97);
    }
    float ndl=dot(n,l);
    float3 receiver=p;
    if(m==1) {
        // The shadow map contains the actual triangles, not the fine pores.
        // Offset towards the light by the depth crossed by the filter taps.
        float3 plane=cross(dfdx(p),dfdy(p));
        float cosine=abs(dot(plane,l))/max(length(plane),1e-12);
        float slope=sqrt(saturate(1.-cosine*cosine))/max(.15,cosine);
        receiver+=l*min(.046,.022*slope);
    }
    // Standing blades cross several shadow-map depth levels per texel.
    // Follow their animated plane to avoid horizontal self-shadow bands.
    float2 gradient=(m==0 || leaf) ? receiverDepthGradient(p,f) : float2(0.);
    float visibility=shadowAt(receiver,ndl,f,shadow,gradient);
    // Keep the full-resolution contact shadows of gravel, roots and feet.
    // Replace only the distant part of the projected silhouette.
    if(m==0 || m==10) visibility=saturate(visibility+bed.x)*(1.-bed.y);
    // Don't stretch the last shadow-map texel across distant sand.
    if(m==0) visibility=mix(visibility,1.,smoothstep(0.,.18,length(uv)));
    float diffuse=fin?.30+.70*abs(ndl):max(ndl,0.);
    float amb=.44+.16*n.y;
    if(median||m==7) {
        // Use the same two-sided lighting at the join from either side.
        diffuse=mix(diffuse,.14+.73*abs(dot(in.fishAxis,l)),attachment);
        amb=mix(amb,.44,attachment);
        gloss*=1.-attachment;
    }
    if(leaf) {
        // At grazing angles blend both sides before the normal flips.
        float facing=smoothstep(.0,.14,dot(n,view));
        float back=mix(.5,smoothstep(-.14,.50,-ndl),facing);
        float against=pow(saturate(dot(-l,view)),3.);
        float thin=transmission*(.36+.64*back);
        float frontLight=.5*(abs(ndl)+facing*ndl);
        diffuse=.20+.78*frontLight+thin*(.39+1.16*(abs(ndl)-frontLight)+.62*against);
        amb=.46+.07*n.y*facing+.17*thin;
        gloss*=facing;
        base*=1.+thin*float3(.09,.11,-.025);
    }
    amb*=ambientOcclusion*screenVisibility;
    float2 q=surfacePoint(p,f);
    float pool=sunPool(q,t);
    float convergence=surfaceWaves(q,dfdx(q),dfdy(q),waves).z;
    // Keep the light concentrated in narrow bands around the wave crests.
    float focus=saturate(.24+6.6*convergence);
    float ca=focus*focus;
    float direct=.433+.46*pool+(.16+.36*pool)*ca;
    float3 fill=float3(.85,.98,.93), key=float3(1.08,1.01,.80);
    float3 reflection=float3(1.,.96,.78);
    float flash=pool*(.26+.74*sqrt(ca));
    if(white) {
        // Upper leaves close to the panel see its full width.
        float crown=smoothstep(.25,2.40,p.y);
        float beam=mix(fixture(q),1.09,.71*crown);
        float sky=overheadLight(p,canopy);
        bool mobile=(m>=5 && m<=9) || m>=13;
        fill=float3(1.02,1.04,1.08);
        key=float3(1.,1.,1.01);
        reflection=float3(1.);
        // Swimmers also receive light scattered back from the open water.
        if(mobile) beam=mix(1.,beam,.54);
        direct=beam*(.68+.34*pool+(.14+.23*pool)*ca);
        flash=beam*(.18+.62*flash);
        float panel=(.42+.58*beam)*(.44+.56*sky);
        amb*=mobile?mix(1.,panel,.46):panel;
        if(m==0 || m==10) {
            visibility=mix(visibility,1.,.19*sky);
            direct*=.94;
        }
        if(leaf) {
            // A thin exposed blade catches light from the whole panel,
            // including some that wraps onto its underside.
            amb*=.80+.51*crown;
            diffuse+=.24*sky*transmission*(.25+.75*crown);
            direct*=1.24;
        }
        if(m>=5&&m<=7) amb*=1.32;
    }
#ifdef HABITAT_PROBES
    // The thin shell and driftwood keep their original direct light and
    // transmitted background. Tint the existing diffuse fill only.
    if(m==2 || m==13 || m==19 || m==23 || m==24){
        fill*=1.+(white?.61:.42)*tankBounce(ambientField,p,n);
    }
#endif
    float3 diffuseColor=base*(fill*amb+key*visibility*diffuse*direct);
    float4 tailRoot=0.;
    bool tetra=m==5 || m==6;
    if(tetra || tetraCaudal(in.material,in.tint.xy)) {
        float3 transmitted=0.;
        if(tetra || -in.restPosition.x-.51<tailRootExtent)
            transmitted=key*direct*tissueLight(p,f,shadow);
        float3 ambient=in.tetraLight.rgb*(white?.90:.68);
        float back=saturate(dot(-l,view));
        if(tetra) {
            float tissue=smoothstep(1.02,1.34,length(in.tint.yz))*(1.-smoothstep(.91,.985,uv.x));
            float width=2.*abs(in.restPosition.z)*in.tetraLight.w;
            float grazing=1.-saturate(dot(normalize(in.normal+float3(0.,.000001,0.)),view));
            float3 scattered=tetraDiffuse(base,diffuseColor,transmitted,ambient*screenVisibility,
                                          ndl,back,grazing,width);
            diffuseColor=mix(diffuseColor,scattered,tissue*(1.-ink)*(1.-.55*overlap));
        }
        tailRoot=tetraTailRoot(in.restPosition.xy,rummy,ink,in.tetraLight.w,ambient,
                               fill*(white?.58:.44),transmitted,back);
    }
    float3 rgb=diffuseColor;
    rgb+=reflection*gloss*pow(max(dot(n,h),0.),shine)*visibility*(.82+1.61*flash);
    if(m>=5&&m<=7) {
        rgb+=reflectedScales*(.35*screenVisibility+(.54+1.63*flash)*visibility)*(1.-.62*saturate(rgb));
        float silver=smoothstep(.18,.66,min(base.r,base.g));
        rgb+=float3(.94,.99,1.)*silver*flash*visibility*(.23+.62*pow(saturate(dot(n,h)),12.));
    }
    if(fin) {
        float rim=pow(1.-saturate(dot(n,view)),2.);
        rgb+=(white?reflection:float3(1.,.975,.82))*flash*visibility*(.32+.42*rim+.52*gloss)*base;
    }
    if(m>=5&&m<=9)rgb+=.035*pow(1.-abs(dot(n,view)),3.)*(1.-attachment);
    // Suppress specular, scale and grazing reflections together, before
    // applying the water column shared by the pupil and the rest of the fish.
    rgb=mix(rgb,diffuseColor,pupilCoverage);
    rgb=mix(rgb,tailRoot.rgb,tailRoot.a);
    float alpha=mix(shellAlpha,1.,tailRoot.a);
    if(fin && in.tint.y==3.) alpha=.975;
    float3 color=throughWater(rgb,p,f,volume);
    if(m==0 && any(uv!=0.)) {
        // Match the background along this exact ray before the last row
        // of triangles, including when looking across a corner.
        color=mix(color,waterBackground(-view,f,volume),smoothstep(0.,.88,length(uv)));
    }
    // Roll off the brightest channel and keep the colour of iridescent scales.
    float peak=max(color.r,max(color.g,color.b));
    if(peak>.79) color*=(.79+.205*(1.-exp(-4.88*(peak-.79))))/peak;
    if(f.forward.w>0.) {
        if(guidePlant(m,in.tint.y)==int(f.forward.w)) {
            float3 pigment=base/max(.15,max(base.r,max(base.g,base.b)));
            color=mix(color,pigment,.33)+.055;
        } else {
            color=guideBackground(color);
        }
    }
    return float4(color,alpha);
}

fragment float4 habitatFragment(Surface in [[stage_in]], constant Frame& f [[buffer(1)]],
                                texture2d<half> bands [[texture(8)]],
                                texture2d<half> penumbra [[texture(9)]],
                                depth2d<float> shadow [[texture(0)]],
                                texture2d_array<float> shells [[texture(4)]],
                                constant AquaWaves& waves [[buffer(3)]],
                                texture3d<half> canopy [[texture(10)]], AMBIENT_TEXTURE
                                texture3d<half> volume [[texture(6)]]) {
    return habitatColor<false>(in,f,waves,shadow,volume,canopy AMBIENT_PASS,shellPigment(in,shells),1.,bedCoverage(in,f,bands,penumbra));
}

// The camera depth pass reserves its upper half for the nearest tetra fan.
// Only a cuticle should occlude ambient light or refract the background.
float cuticleDepth(float packedDepth) { return min(1.,2.*packedDepth); }

// Half-resolution SSAO. Positions are reconstructed in camera space (+Z is
// away from the eye); radius and bias stay in scene units as the camera moves.
float aoViewZ(float d) { return 1./(1./50.+(1.-d)*(1./.07-1./50.)); }
float3 aoPosition(int2 pixel,float2 size,float z,constant Frame& f) {
    float2 ndc=(float2(pixel)+.5)/size*2.-1.;
    return z*float3(ndc*float2(f.rightAspect.w,-1.)*f.upTan.w,1.);
}
float aoHorizon(float3 delta,float3 normal,float radius) {
    float d2=dot(delta,delta);
    float angle=(dot(normal,delta)-.006)*rsqrt(max(d2,.000001));
    return saturate(angle-.045)*(1.-smoothstep(.08*radius,radius,sqrt(d2)));
}
// Each AO pixel looks up 32 neighbouring depth pairs. Gather the exact shell
// samples once on the AO grid, retaining both depths at full precision.
kernel void gatherDepths(depth2d<float,access::read> opaque [[texture(0)]],
                         depth2d<float,access::read> shell [[texture(1)]],
                         texture2d<float,access::write> depths [[texture(2)]],
                         uint2 id [[thread_position_in_grid]]) {
    uint2 size=uint2(opaque.get_width(),opaque.get_height());
    if(any(id>=size)) return;
    uint2 sq=uint2((float2(id)+.5)/float2(size)*float2(shell.get_width(),shell.get_height()));
    depths.write(float4(opaque.read(id),cuticleDepth(shell.read(sq)),0.,1.),id);
}
kernel void screenOcclusion(texture2d<float,access::read> depths [[texture(0)]],
                            texture2d<half,access::write> result [[texture(1)]],
                            constant Frame& f [[buffer(1)]],uint2 id [[thread_position_in_grid]]) {
    int2 size=int2(depths.get_width(),depths.get_height()), p=int2(id);
    if(any(p>=size)) return;
    float d=depths.read(id).x,z=aoViewZ(d);
    float visibility=1.;
    if(d<1.) {
        float3 center=aoPosition(p,float2(size),z,f);
        // Pick the neighbour closest in depth on each axis so foreground
        // silhouettes do not tilt the receiving surface toward the background.
        int2 px=min(p+int2(1,0),size-1),mx=max(p-int2(1,0),0);
        int2 py=min(p+int2(0,1),size-1),my=max(p-int2(0,1),0);
        float3 r=aoPosition(px,float2(size),aoViewZ(depths.read(uint2(px)).x),f)-center;
        float3 l=center-aoPosition(mx,float2(size),aoViewZ(depths.read(uint2(mx)).x),f);
        float3 b=aoPosition(py,float2(size),aoViewZ(depths.read(uint2(py)).x),f)-center;
        float3 t=center-aoPosition(my,float2(size),aoViewZ(depths.read(uint2(my)).x),f);
        float3 dx=p.x>0 && (px.x==p.x || abs(l.z)<abs(r.z)) ? l:r;
        float3 dy=p.y>0 && (py.y==p.y || abs(t.z)<abs(b.z)) ? t:b;
        float3 n=cross(dx,dy);
        n*=rsqrt(max(dot(n,n),1e-20));
        constexpr float radius=.46;
        float pixels=radius*float(size.y)/(2.*f.upTan.w*z);
        constexpr float2 directions[]={{.98,.20},{.55,.83},{-.20,.98},{-.83,.55},
                                       {-.98,-.20},{-.55,-.83},{.20,-.98},{.83,-.55}};
        constexpr float rings[]={.065,.19,.44,.83};
        // Interleave angles and radii within a 4x4 tile. A stationary camera
        // gets identical samples on every frame, including while paused.
        uint tile=(id.x&3u)+4u*(id.y&3u);
        float angle=float((tile*7u)%16u)*(.785398/16.);
        float2 rotation=float2(cos(angle),sin(angle));
        float jitter=.75+.5*float((tile*11u)%16u)/15.;
        float sum=0.;
        for(uint i=0;i<8;i++) {
            float2 dir=directions[i]*rotation.x+float2(-directions[i].y,directions[i].x)*rotation.y;
            float horizon=0.;
            for(uint j=0;j<4;j++) {
                int2 q=p+int2(round(dir*(pixels*rings[j]*jitter)));
                if(any(q<0)||any(q>=size)||all(q==p)) continue;
                float2 pair=depths.read(uint2(q)).xy;
                float zd=aoViewZ(pair.x);
                float3 ray=aoPosition(q,float2(size),1.,f);
                horizon=max(horizon,aoHorizon(ray*zd-center,n,radius));
                float zs=aoViewZ(pair.y);
                if(zs<zd) horizon=max(horizon,.38*aoHorizon(ray*zs-center,n,radius));
            }
            sum+=horizon;
        }
        visibility=1.-min(.62,1.65*sum/8.);
    }
    result.write(half4(half(visibility),half(z),0,1),id);
}

// Smooth the interleaved samples without borrowing occlusion across a silhouette.
kernel void filterOcclusion(texture2d<half,access::read> raw [[texture(0)]],
                            texture2d<half,access::write> result [[texture(1)]],
                            uint2 id [[thread_position_in_grid]]) {
    int2 size=int2(raw.get_width(),raw.get_height());
    if(any(int2(id)>=size)) return;
    float z=float(raw.read(id).g),total=0.,weight=0.;
    for(int y=-2;y<=2;y++) for(int x=-2;x<=2;x++) {
        int2 q=clamp(int2(id)+int2(x,y),int2(0),size-1);
        float2 tap=float2(raw.read(uint2(q)).rg);
        float w=float((3-abs(x))*(3-abs(y)))*(1.-smoothstep(.015,.055+.01*z,abs(tap.y-z)));
        total+=tap.x*w;
        weight+=w;
    }
    result.write(half4(half(total/weight),half(z),0,1),id);
}

fragment float4 occludedHabitatFragment(Surface in [[stage_in]],constant Frame& f [[buffer(1)]],
                                         texture2d<half> bands [[texture(8)]],
                                         texture2d<half> penumbra [[texture(9)]],
                                         depth2d<float> shadow [[texture(0)]],
                                         texture2d_array<float> shells [[texture(4)]],
                                         texture2d<half,access::read> ao [[texture(5)]],
                                         constant float2& viewport [[buffer(2)]],
                                         constant AquaWaves& waves [[buffer(3)]],
                                         texture3d<half> canopy [[texture(10)]], AMBIENT_TEXTURE
                                         texture3d<half> volume [[texture(6)]]) {
    int2 size=int2(ao.get_width(),ao.get_height());
    float2 q=in.position.xy/viewport*float2(size)-.5,frac=fract(q);
    float z=aoViewZ(in.position.z), amount=0.;
    // Bilinear weights fade to neutral across depth discontinuities.
    for(int y=0;y<=1;y++) for(int x=0;x<=1;x++) {
        int2 tap=clamp(int2(floor(q))+int2(x,y),int2(0),size-1);
        float2 sample=float2(ao.read(uint2(tap)).rg);
        float w=(x?frac.x:1.-frac.x)*(y?frac.y:1.-frac.y);
        amount+=w*(1.-sample.x)*(1.-smoothstep(.015,.055+.01*z,abs(z-sample.y)));
    }
    return habitatColor<false>(in,f,waves,shadow,volume,canopy AMBIENT_PASS,shellPigment(in,shells),1.-amount,bedCoverage(in,f,bands,penumbra));
}

// Where no shell needs the split, composite the nearest fan over the light
// of the more distant fins. Allow for rounding between the two viewports.
bool foregroundLayer(float4 position,depth2d<float,access::read> depth) {
    float separator=depth.read(uint2(position.xy));
    if(separator<.5) return position.z<cuticleDepth(separator);
    return separator<1. && position.z<=2.*separator-1.+.000002;
}

// Move transparent detail into the background pass as the projected
// blur grows. In-focus membranes still transmit a softened background.
float distantCoverage(float defocus,constant Frame& f) {
    return smoothstep(.0006,.0032,f.focus.y*defocus);
}
float distantCoverage(float3 world,constant Frame& f) {
    float z=dot(world-f.eyeTime.xyz,f.forward.xyz);
    return distantCoverage(saturate(1.-f.focus.x/max(z,.07)),f);
}

// Split source-over opacity a across the lens. The two transmissions
// must multiply to 1-a, even where the two passes partially overlap.
float remainingOpacity(float a,float weight) {
    return a*(1.-weight)/max(1.-a*weight,.0001);
}

fragment float4 layeredShellFragment(Surface in [[stage_in]],constant Frame& f [[buffer(1)]],
                                    constant uint& distant [[buffer(0)]],
                                    depth2d<float> shadow [[texture(0)]],
                                    depth2d<float,access::read> shellDepth [[texture(1)]],
                                    texture2d_array<float> shells [[texture(4)]],
                                    constant AquaWaves& waves [[buffer(3)]],
                                    texture3d<half> canopy [[texture(10)]], AMBIENT_TEXTURE
                                    texture3d<half> volume [[texture(6)]]) {
    float3 opticalNormal=cuticleNormal(in);
    float tolerance=2.*fwidth(in.position.z)+.000015;
    if(dot(in.normal,f.eyeTime.xyz-in.world)<=0.) discard_fragment();
    float weight=distantCoverage(in.world,f);
    bool buried=in.position.z>cuticleDepth(shellDepth.read(uint2(in.position.xy)))+tolerance;
    if(distant ? weight<=0. : (!buried || weight>=1.)) discard_fragment();
    in.normal=opticalNormal;
    float4 surface=habitatColor<false>(in,f,waves,shadow,volume,canopy AMBIENT_PASS,shellPigment(in,shells));
    // The buried base blends into the tissue under the carapace.
    if(buried && (in.material==23. || in.material==24.)) surface.a*=smoothstep(.06,.49,in.uv.x);
    surface.a=distant ? surface.a*weight : remainingOpacity(surface.a,weight);
    return surface;
}

fragment float4 shellFragment(Surface in [[stage_in]],constant Frame& f [[buffer(1)]],
                              depth2d<float> shadow [[texture(0)]],
                              texture2d<float> scene [[texture(2)]],
                              depth2d<float,access::read> opaqueDepth [[texture(3)]],
                              texture2d_array<float> shells [[texture(4)]],
                              constant AquaWaves& waves [[buffer(3)]],
                              texture3d<half> canopy [[texture(10)]], AMBIENT_TEXTURE
                              texture3d<half> volume [[texture(6)]]) {
    float3 n=normalize(in.normal);
    float3 opticalNormal=cuticleNormal(in);
    float facing=dot(n,normalize(f.eyeTime.xyz-in.world));
    // A single continuous surface filters what is underneath it once.
    if(facing<=0.) discard_fragment();
    float2 size=float2(scene.get_width(),scene.get_height());
    float distance=max(.07,dot(in.world-f.eyeTime.xyz,f.forward.xyz));
    float farWeight=distantCoverage(saturate(1.-f.focus.x/distance),f);
    if(farWeight>=1.) discard_fragment();
    float core=smoothstep(.01,.52,in.uv.x)*(1.-smoothstep(.85,1.,in.uv.x));
    float thickness=(.36+.64*core)*(.38+.62*facing);
    if(in.material==13.) thickness*=1.-.83*smoothstep(.92,1.08,in.uv.x);
    if(in.material==23. || in.material==24.) {
        // Path length through these small outgrowths is shorter than through the body.
        thickness=clamp(in.surfaceDetail/.10,.035,.36)*(.45+.55*facing);
    }
    float pixelsPerUnit=size.y/(2.*f.upTan.w*distance);
    float radius=clamp(.010*in.tint.x*pixelsPerUnit*thickness,.35,10.);
    float3 refraction=.35*n+.8*(opticalNormal-n);
    float2 bend=float2(dot(refraction,f.rightAspect.xyz),-dot(refraction,f.upTan.xyz))*radius;
    constexpr sampler linearSampler(coord::normalized,address::clamp_to_edge,filter::linear);
    float3 sum=float3(0.); float total=0.;
    // Compact Gaussian stencil. Reject nearer silhouettes so the eye, a passing
    // fish or a blade of grass cannot smear sideways into the transmitting shell.
    for(int y=-3;y<=3;y++) for(int x=-3;x<=3;x++) {
        float2 delta=float2(float(x)+.5*(abs(y)%2),float(y)*.866);
        if(dot(delta,delta)>10.) continue;
        float2 tap=clamp(in.position.xy+bend+delta*radius*.52,float2(.5),size-.5);
        if(opaqueDepth.read(uint2(tap))+.000015<in.position.z) continue;
        float weight=exp(-.28*dot(delta,delta));
        sum+=weight*scene.sample(linearSampler,tap/size).rgb; total+=weight;
    }
    float3 behind=total>.001 ? sum/max(total,.001) : scene.read(uint2(in.position.xy)).rgb;
    in.normal=opticalNormal;
    float4 cuticle=habitatColor<false>(in,f,waves,shadow,volume,canopy AMBIENT_PASS,shellPigment(in,shells));
    // Fade the local tissue filter too, leaving just the lens at full blur.
    if(farWeight>0.) behind=mix(behind,scene.read(uint2(in.position.xy)).rgb,farWeight);
    cuticle.a=remainingOpacity(cuticle.a,farWeight);
    return float4(mix(behind,cuticle.rgb,cuticle.a),1.);
}

// Projected radius in image heights, limited as objects pass the lens.
float nearDisk(float inverseZ,constant Frame& f) {
    return f.focus.w*saturate(f.focus.z*inverseZ-1.);
}

float thinCoverage(Surface in,constant Frame& f,depth2d<float,access::read> depth,uint layer) {
    float farWeight=distantCoverage(in.world,f);
    if(layer==AquaDistantDetail) return farWeight;
    if(foregroundLayer(in.position,depth)!=bool(layer)) return 0.;
    return 1.-farWeight;
}

// Transmit first multiplies the completed background. Scatter then screens
// in the returning light. For an isolated layer the result is exactly
// background*(1-alpha) + surface*alpha. Overlaps approximate layered cuticle
// without view-dependent sorting, extra render targets, or a depth write.
fragment float4 transmitFragment(Surface in [[stage_in]], constant Frame& f [[buffer(1)]],
                                 depth2d<float> shadow [[texture(0)]],
                                 depth2d<float,access::read> shellDepth [[texture(1)]],
                                 constant uint& passIndex [[buffer(0)]],
                                 constant AquaWaves& waves [[buffer(3)]],
                                 texture3d<half> canopy [[texture(10)]], AMBIENT_TEXTURE
                                 texture3d<half> volume [[texture(6)]]) {
    float weight=thinCoverage(in,f,shellDepth,passIndex);
    if(weight<=0.) discard_fragment();
    float4 layer=saturate(habitatColor<true>(in,f,waves,shadow,volume,canopy AMBIENT_PASS));
    layer.a*=weight;
    float3 light=layer.a*layer.rgb;
    return float4((1.-layer.a)/max(1.-light,float3(.0001)),1.);
}
fragment float4 scatterFragment(Surface in [[stage_in]], constant Frame& f [[buffer(1)]],
                                depth2d<float> shadow [[texture(0)]],
                                 depth2d<float,access::read> shellDepth [[texture(1)]],
                                 constant uint& passIndex [[buffer(0)]],
                                 constant AquaWaves& waves [[buffer(3)]],
                                 texture3d<half> canopy [[texture(10)]], AMBIENT_TEXTURE
                                 texture3d<half> volume [[texture(6)]]) {
    float weight=thinCoverage(in,f,shellDepth,passIndex);
    if(weight<=0.) discard_fragment();
    float4 layer=saturate(habitatColor<true>(in,f,waves,shadow,volume,canopy AMBIENT_PASS));
    layer.a*=weight;
    // Limit the blur of opaque markings to the layer's own depth. Clear
    // parts transmit the softer image behind them. Alpha is free until
    // focusBackground resolves these layers back to an opaque image.
    float limit=1.;
    if(passIndex==AquaDistantDetail) {
        float z=dot(in.world-f.eyeTime.xyz,f.forward.xyz);
        limit=mix(1.,saturate(1.-f.focus.x/max(z,.07)),smoothstep(.12,.84,layer.a));
    } else if(f.focus.w>0.) {
        // After background focus, the minimum alpha channel is free to
        // carry the radius of translucent details that never write depth.
        float z=dot(in.world-f.eyeTime.xyz,f.forward.xyz);
        limit=1.-nearDisk(1./max(z,.07),f)*smoothstep(.015,.24,layer.a)/f.focus.w;
    }
    return float4(layer.rgb*layer.a,limit);
}

struct Sky {float4 position [[position]]; float2 uv;};
vertex Sky skyVertex(uint i [[vertex_id]]) {
    float2 p=float2((i<<1)&2,i&2)*2.-1.;
    return {float4(p,.99999,1.),p};
}
float foregroundRadius(uint2 q,float alpha,constant Frame& f,depth2d<float,access::read> depth,
                       depth2d<float,access::read> shells) {
    // Shell depths are in [0,.5). Tetra fins in [.5,1] use alpha.
    float d=min(depth.read(q),2.*shells.read(q));
    float inverseZ=1./50.+(1.-d)*(1./.07-1./50.);
    return max(nearDisk(inverseZ,f),f.focus.w*(1.-alpha));
}

// Work on the completed scene so the carapace, feelers and fins stay
// together. Store the radius relative to the aperture in the fourth channel.
kernel void gatherForeground(texture2d<half,access::read> scene [[texture(0)]],
                             depth2d<float,access::read> depth [[texture(1)]],
                             depth2d<float,access::read> shells [[texture(2)]],
                             texture2d<half,access::write> layer [[texture(3)]],
                             constant Frame& f [[buffer(0)]],uint2 p [[thread_position_in_grid]]) {
    if(p.x>=layer.get_width() || p.y>=layer.get_height()) return;
    uint2 end=uint2(scene.get_width(),scene.get_height())-1;
    float3 color=0.;
    float radius=0.;
    for(uint y=0;y<2;y++) for(uint x=0;x<2;x++) {
        uint2 q=min(2*p+uint2(x,y),end);
        float4 c=float4(scene.read(q));
        color+=c.rgb;
        radius+=foregroundRadius(q,c.a,f,depth,shells);
    }
    layer.write(half4(float4(.25*color,.25*radius/f.focus.w)),p);
}

// Separable compact bell. A defocused neighbour can spread across a sharp
// edge, but a sharp sample cannot pull a sharp outline into the foreground.
// Integrate differences from the centre: missing coverage at the outside of
// a silhouette keeps the original colour underneath instead of a dark rim.
kernel void softenForeground(texture2d<half,access::read> src [[texture(0)]],
                             texture2d<half,access::write> dst [[texture(1)]],
                             constant int2& axis [[buffer(0)]],constant float& reach [[buffer(1)]],
                             uint2 p [[thread_position_in_grid]]) {
    if(p.x>=src.get_width() || p.y>=src.get_height()) return;
    int2 end=int2(src.get_width(),src.get_height())-1;
    float4 center=float4(src.read(p));
    float spread=center.a;
    float3 delta=0.;
    float total=0.;
    int bound=int(ceil(reach));
    for(int i=-bound;i<=bound;i++) {
        uint2 q=uint2(clamp(int2(p)+axis*i,int2(0),end));
        float4 tap=float4(src.read(q));
        float width=max(center.a,tap.a)*reach+.5;
        float d=abs(float(i))/width;
        float kernelWeight=max(0.,1.-d*d);
        float w=.9375*kernelWeight*kernelWeight/width;
        total+=w;
        delta+=(tap.rgb-center.rgb)*w;
        spread=max(spread,tap.a*kernelWeight);
    }
    dst.write(half4(float4(center.rgb+delta/max(total,1.),spread)),p);
}

// Catmull-Rom reconstruction after MSAA resolve. The two positive centre
// weights on each axis share one bilinear lookup (nine taps instead of 16).
float3 upscaleScene(Sky in,texture2d<float> scene) {
    constexpr sampler edge(coord::normalized,address::clamp_to_edge,filter::linear);
    float2 size=float2(scene.get_width(),scene.get_height());
    float2 p=(in.uv*float2(.5,-.5)+.5)*size-.5;
    float2 f=fract(p), center=floor(p)+.5;
    float2 left=-.5*f*(1.-f)*(1.-f), right=-.5*f*f*(1.-f);
    float2 middle=1.-left-right;
    float2 offset=f*(.5+f*(2.-1.5*f))/middle;
    float2 uv[]={(center-1.)/size,(center+offset)/size,(center+2.)/size};
    float2 weight[]={left,middle,right};
    float3 color=0.;
    for(uint y=0;y<3;y++) for(uint x=0;x<3;x++) {
        color+=weight[x].x*weight[y].y*scene.sample(edge,float2(uv[x].x,uv[y].y),level(0.)).rgb;
    }
    return saturate(color);
}
float3 focusedScene(float2 uv,float3 sharp,float4 center,uint2 q,float2 size,
                    texture2d<float> scene,texture2d<half> foreground,
                    depth2d<float,access::read> depth,depth2d<float,access::read> shells,
                    constant Frame& f) {
    constexpr sampler edge(coord::normalized,address::clamp_to_edge,filter::linear);
    float reach=.5*f.focus.w*size.y;
    if(reach<=.24) return sharp;
    if(f.focus.y==0.) {
        // The deep field of the tank only needs a small, local disk.
        // Skip both intermediate textures and all taps on sharp surfaces.
        float r=size.y*foregroundRadius(q,center.a,f,depth,shells);
        if(r<.35) return sharp;
        float3 sum=sharp*2.;
        for(int i=0;i<8;i++) {
            float angle=float(i)*.785398163;
            float2 offset=float2(cos(angle),sin(angle))*(.62*r);
            sum+=scene.sample(edge,uv+offset/size,level(0.)).rgb;
        }
        return mix(sharp,sum*.1,smoothstep(.35,1.25,r));
    }
    uv*=size/(2.*float2(foreground.get_width(),foreground.get_height()));
    float4 soft=float4(foreground.sample(edge,uv));
    return mix(sharp,soft.rgb,smoothstep(.24,1.12,soft.a*reach));
}
// The input uses display-like values. Approximate light energy before
// averaging: the flash from one scale must survive a dark 4x4 neighbourhood.
kernel void extractLight(texture2d<half,access::read> scene [[texture(0)]],
                         texture2d<half,access::write> highlights [[texture(1)]],
                         texture2d<half,access::read> foreground [[texture(2)]],
                         constant Frame& f [[buffer(0)]],uint2 p [[thread_position_in_grid]]) {
    if(p.x>=highlights.get_width() || p.y>=highlights.get_height()) return;
    uint2 end=uint2(scene.get_width(),scene.get_height())-1;
    float reach=.5*f.focus.w*scene.get_height();
    bool close=f.focus.y>0. && reach>.24;
    half threshold=whiteLight(f)?.49h:.395h;
    half3 sum=0.h;
    for(uint y=0;y<AquaBloomBlock;y++) for(uint x=0;x<AquaBloomBlock;x++) {
        uint2 q=min(uint(AquaBloomBlock)*p+uint2(x,y),end);
        half3 c=scene.read(q).rgb;
        if(close) {
            half4 soft=foreground.read(q/2);
            c=mix(c,soft.rgb,half(smoothstep(.24,1.12,float(soft.a)*reach)));
        }
        half peak=max(c.r,max(c.g,c.b));
        half brightness=mix(dot(c,half3(.22h,.70h,.08h)),peak,.43h);
        half gate=smoothstep(threshold,threshold+.43h,brightness);
        sum+=c*c*gate;
    }
    highlights.write(half4(sum*(1.h/half(AquaBloomBlock*AquaBloomBlock)),1.h),p);
}

// A short core, followed by a much wider and fainter skirt. The same
// normalised filter runs at both scales. Clamp rather than wrap at the glass.
kernel void spreadLight(texture2d<half> src [[texture(0)]],
                        texture2d<half,access::write> dst [[texture(1)]],
                        constant float& stride [[buffer(0)]],uint2 p [[thread_position_in_grid]]) {
    if(p.x>=dst.get_width() || p.y>=dst.get_height()) return;
    constexpr sampler edge(coord::pixel,address::clamp_to_edge,filter::linear);
    float2 center=(float2(p)+.5)*stride;
    half3 sum=0.h;
    for(int j=0;j<4;j++) for(int i=0;i<4;i++) {
        float2 offset=(float2(i,j)-1.5)*(stride==1.?1.52:3.55);
        half w=(i==1 || i==2?3.h:1.h)*(j==1 || j==2?3.h:1.h);
        sum+=src.sample(edge,center+offset,level(0.)).rgb*w;
    }
    dst.write(half4(sum*(1.h/64.h),1.h),p);
}

// Apply one curve after the transparent layers and focus passes. Both
// exposures are fixed, so a passing silver flank cannot dim the whole tank.
float3 develop(float3 c,float3 light,bool day) {
    float luma=dot(c,float3(.22,.70,.08));
    float contrast=(day?.46:.35)*(luma-.305)*(1.-luma);
    c*=1.+contrast;
    // Diffusion picks up a little neutral light alongside the reflected hue.
    light=mix(light,float3(dot(light,float3(.22,.70,.08))),.18);
    // Reduce the extra exposure inside a broad bright surface. Its
    // neighbours still receive the light and its fine texture remains.
    light*=(.45+.55*smoothstep(.025,.24,luma))*(1.-.83*smoothstep(.27,.86,luma));
    c=sqrt((c+.11)*(c+.11)+light)-.11;
    float peak=max(c.r,max(c.g,c.b));
    // A smooth shoulder approaches white from below even when one
    // channel dominates. Scale all three together to retain the hue.
    constexpr float knee=.815;
    if(peak<=knee) return c;
    float x=(peak-knee)/(1.-knee);
    float mapped=knee+(peak-knee)*rsqrt(sqrt(1.+x*x*x*x));
    return c*(mapped/peak);
}
fragment float4 presentScene(Sky in [[stage_in]],texture2d<float> scene [[texture(0)]],
                             texture2d<half> foreground [[texture(1)]],
                             depth2d<float,access::read> depth [[texture(2)]],
                             depth2d<float,access::read> shells [[texture(3)]],
                             texture2d<half> bloom [[texture(4)]],texture2d<half> glow [[texture(5)]],
                             constant Frame& f [[buffer(0)]],
                             constant uint& upscale [[buffer(1)]]) {
    constexpr sampler edge(coord::normalized,address::clamp_to_edge,filter::linear);
    float2 uv=in.uv*float2(.5,-.5)+.5;
    float2 size=float2(scene.get_width(),scene.get_height());
    uint2 q=min(uint2(uv*size),uint2(size)-1);
    float4 center=scene.read(q);
    float3 sharp=upscale?upscaleScene(in,scene):center.rgb;
    float3 c=focusedScene(uv,sharp,center,q,size,scene,foreground,depth,shells,f);
    if(f.forward.w>0.) return float4(c,1.);
    float2 coreUV=uv*size/(float(AquaBloomBlock)*float2(bloom.get_width(),bloom.get_height()));
    float2 haloUV=uv*size/(float(AquaBloomBlock*AquaBloomScale)*float2(glow.get_width(),glow.get_height()));
    float3 core=float3(bloom.sample(edge,coreUV,level(0.)).rgb);
    float3 halo=float3(glow.sample(edge,haloUV,level(0.)).rgb);
    return float4(develop(c,.205*core+.18*halo,whiteLight(f)),1.);
}
fragment float4 copyScene(Sky in [[stage_in]], texture2d<float> scene [[texture(2)]]) {
    return scene.read(uint2(in.position.xy));
}
// Background-only circle of confusion. Projected depth is affine in 1/z.
fragment float4 focusBackground(Sky in [[stage_in]], constant Frame& f [[buffer(1)]],
                                constant uint& preserveSamples [[buffer(0)]],
                                depth2d<float,access::read> shells [[texture(1)]],
                                texture2d<float> color [[texture(2)]],
                                depth2d<float> depth [[texture(3)]]) {
    uint2 pixel=uint2(in.position.xy);
    float4 center=color.read(pixel);
    constexpr float nearClip=.07,farClip=50.;
    constexpr float invSpan=1./nearClip-1./farClip;
    float inverseZ=1./farClip+(1.-depth.read(pixel))*invSpan;
    float defocus=min(center.a,saturate(1.-f.focus.x*inverseZ));
    // The transparent pass leaves opaque depth intact. Only constrain the
    // disk where the shell itself is moving into the background image.
    float shellDepth=2.*shells.read(pixel);
    if(shellDepth<1.) {
        float shellBlur=saturate(1.-f.focus.x*(1./farClip+(1.-shellDepth)*invSpan));
        defocus=mix(defocus,min(defocus,shellBlur),distantCoverage(shellBlur,f));
    }
    float radius=defocus*f.focus.y*color.get_height();
    if(radius<.35) {
        if(preserveSamples) discard_fragment();
        return center;
    }

    // A nearer surface can contribute only if its own blur disk reaches
    // this pixel. Test all four texels of the bilinear tap. This softens
    // distant silhouettes without pulling sharp scales into the background.
    float focalDepth=1.-(1./f.focus.x-1./farClip)/invSpan;
    float depthSpan=defocus/(f.focus.x*invSpan);
    constexpr sampler gate(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    constexpr sampler linearColor(coord::normalized,address::clamp_to_edge,filter::linear);
    // Rotate a sunflower disk per output pixel. The pattern is fixed
    // across frames, and a bright edge no longer leaves a row of copies.
    float angle=6.283185*fract(52.982*fract(dot(in.position.xy,float2(.06711056,.00583715))));
    float2 direction=float2(cos(angle),sin(angle));
    float2 size=float2(color.get_width(),color.get_height());
    float total=mix(1.,.25,smoothstep(2.,7.,radius));
    float3 sum=center.rgb*total;
    constexpr uint taps=24;
    for(uint i=0;i<taps;i++) {
        float r2=(float(i)+.5)/float(taps);
        float r=sqrt(r2);
        float2 uv=(in.position.xy+direction*(r*radius))/size;
        float depthLimit=focalDepth+r*depthSpan;
        direction=-.7373689*direction+.6754903*float2(-direction.y,direction.x);
        float weight=1.-.65*r2;
        if(depth.sample_compare(gate,uv,depthLimit)<.999) continue;
        sum+=color.sample(linearColor,uv).rgb*weight;
        total+=weight;
    }
    return float4(sum/total,1.);
}

float3 waterBackground(float3 dir,constant Frame& f,texture3d<half> volume) {
    float3 p=f.eyeTime.xyz+dir*17.;
    float sun=sunPool(surfacePoint(p,f),f.eyeTime.w);
    float3 bg=waterTint(p.y,f)+sun*(whiteLight(f)?float3(.014,.022,.029):float3(.07,.082,.055))*smoothstep(-2.,6.,p.y);
    float farBank=fbm(float3(p.x*.54,p.y*.6,p.z*.42));
    if(whiteLight(f)) {
        float open=1.-smoothstep(.7,9.,abs(p.x));
        bg*=.49+.49*open+.15*smoothstep(.33,.78,farBank+.052*p.y);
    } else bg*=.68+.32*smoothstep(.33,.78,farBank+.052*p.y);
    bg=throughWater(bg,p,f,volume);
    return bg;
}

// The sand and the light volume end at the same pane. Its reflection is
// parameterized in tank space, with the surface along the top of the map.
float2 paneUV(float2 p) {
    return float2(.5+.5*p.x/paneHalfWidth,(waterSurfaceY-p.y)/(waterSurfaceY-paneBottom));
}

float softPanel(float2 p,float2 center,float2 extent,float blur) {
    float2 edge=smoothstep(-blur,blur,extent-abs(p-center));
    return edge.x*edge.y;
}

// Soft window light through a sheer curtain, broken up by the garden
// outside. Keep the darkest part of the wall behind the lower shoal.
float3 windowLight(float2 wall,bool day) {
    float window=softPanel(wall,float2(-7.25,6.),float2(8.15,6.25),1.12);
    float frame=softPanel(wall,float2(-6.55,5.),float2(.39,8.),.70);
    float crossbar=softPanel(wall,float2(-7.,3.86),float2(8.5,.19),.78);
    float folds=sin(wall.x*3.3+.12*wall.y+sin(wall.x*1.37));
    float curtain=1.-smoothstep(-10.,-7.8,wall.x+.05*wall.y);
    float garden=noise3(float3(wall*.57,3.71));
    float high=smoothstep(1.25,6.7,wall.y+2.45*(garden-.52));
    float sky=window*(.11+.77*high+.27*garden)*(1.-.78*frame)*(1.-.53*crossbar);
    sky*=1.-curtain*(.34+.14*folds);
    float3 room=(day?float3(.165,.164,.141):float3(.094,.069,.037))*sky;
    room-=float3(.048,.054,.061)*window*(frame+.67*crossbar);
    room+=float3(.022,.018,.014)*curtain*window*(1.-folds);
    return room;
}

// Two out-of-focus planes outside the aquarium. Follow the refracted ray
// from the glass to the window and to a closer shelf in front of it.
template<bool direct>
float3 behindGlass(float3 bg,float3 origin,float3 ray,constant Frame& f,texture2d<float> glass) {
    if(ray.z>=0. || origin.z<=rearZ)return bg;
    float distance=(origin.z-rearZ)/max(-ray.z,.001);
    float2 pane=origin.xy+distance*ray.xy;
    float edge=paneHalfWidth-abs(pane.x);
    float visibility=smoothstep(0.,1.45,edge)*smoothstep(.15,1.95,pane.y)
                    *(1.-smoothstep(waterSurfaceY-.25,waterSurfaceY+.65,pane.y));
    if(visibility<=0.)return bg;
    // Parallel glass faces: only the net water-to-air bend changes the
    // outgoing direction. Fade the room before total internal reflection.
    bool day=whiteLight(f);
    float2 tangent=ray.xy*1.333;
    float cosine2=1.-dot(tangent,tangent);
    float2 slope=tangent*rsqrt(max(.06,cosine2));
    float3 room=windowLight(pane+10.*slope,day);
    float2 shelf=pane+3.2*slope;
    float cabinet=softPanel(shelf,float2(8.2,.65),float2(4.4,3.1),.60);
    float ledge=softPanel(shelf,float2(8.2,3.77),float2(4.5,.16),.38);
    float books=softPanel(shelf,float2(5.35,5.),float2(.74,1.33),.56)
               +softPanel(shelf,float2(7.1,4.77),float2(.80,1.1),.49);
    float shade=softPanel(shelf,float2(6.9,4.91),float2(.3,1.),.29);
    float light=smoothstep(.0,.32,cosine2);
    room+=float3(.085,.059,.035)*(ledge+.59*shade);
    float3 result=bg*(1.-light*(.28*cabinet+.185*books))+room*light;
    // The reflection map is projected for the eye, not for a second
    // bounce off the water surface. Only reflect the room on that path.
    if(direct) {
        constexpr sampler linear(coord::normalized,address::clamp_to_edge,filter::linear,mip_filter::linear);
        float4 reflected=glass.sample(linear,paneUV(pane),level(1.2));
        float weight=.15+.22*(1.-light);
        result+=weight*(reflected.rgb*(day?.53:.30)-reflected.a*result);
    }
    return mix(bg,result,visibility);
}

// Off-axis view from the eye reflected across the mean water level.
// Keep the horizon at one edge so every texel covers an upward view ray.
struct MirrorImage { float4 position [[position]]; float4 color; };
float2 mirrorPlane(float3 ray,constant Frame& f) {
    float rise=max(f.forward.y,0.);
    float run=max(.5,f.upTan.y-rise*f.upTan.w);
    float width=f.rightAspect.w*f.upTan.w/run+.12;
    float height=max(.58,(rise+f.upTan.w*f.upTan.y)/run+.24);
    return float2(dot(ray,f.rightAspect.xyz)/width,2.*ray.y/height);
}
float mirrorDepth(float3 ray,constant Frame& f) {
    return dot(ray.xz,float2(f.rightAspect.z,-f.rightAspect.x));
}
vertex MirrorImage mirrorVertex(uint id [[vertex_id]],device const Vertex* vs [[buffer(0)]],
        constant Frame& f [[buffer(1)]],device const Pose* poses [[buffer(2)]],
        device const AquaShrimpRig* rigs [[buffer(3)]],constant uint& rear [[buffer(4)]]) {
    Vertex v=vs[id];
    float3 p,n;
    deform(v,f,poses,rigs,p,n);
    float4 clip;
    if(rear) {
        // Project the real geometry through the back pane from the reflected eye.
        float h=f.eyeTime.z-rearZ;
        float z=h+p.z-rearZ;
        float2 q=f.eyeTime.xy+(p.xy-f.eyeTime.xy)*h/max(.01,z);
        float2 xy=paneUV(q)*float2(2.,-2.)+float2(-1.,1.);
        clip=float4(xy*z,p.z-rearZ,z);
    } else if(f.lightRight.w>0.) {
        // Seen from air, this map looks down through the free surface.
        // Iterate the point of refraction on the still plane. The short
        // ripples perturb this lookup only at presentation time.
        float2 q=p.xz;
        for(int i=0;i<3;i++) {
            float3 d=normalize(float3(q.x,waterSurfaceY,q.y)-f.eyeTime.xyz);
            q=p.xz-d.xz*(waterSurfaceY-p.y)*rsqrt(1.333*1.333-dot(d.xz,d.xz));
        }
        clip=float4(q.x/paneHalfWidth,-(q.y+1.5)/7.5,(waterSurfaceY-p.y)/7.,1.);
    } else {
        float3 ray=p-f.eyeTime.xyz;
        ray.y=2.*waterSurfaceY-f.eyeTime.y-p.y;
        float z=mirrorDepth(ray,f);
        float2 xy=mirrorPlane(ray,f);
        clip=float4(xy.x,xy.y-z,z-.05,z);
    }
    // Both reflections are filtered over several pixels. Resolve the broad
    // pigmentation and silhouettes here, leaving scales and veins to the main view.
    float3 color;
    float opacity=1.;
    if(v.material==20.) color=float3(.81,.43,.13);
    else if(v.animal>=0.) {
        color=mix(float3(.84,.84,.73),float3(.13,.20,.18),smoothstep(.52,.96,v.uv.y));
        if(v.material==5.) {
            if(v.uv.x<.65 && v.uv.y<.52) color=float3(.85,.09,.05);
            if(abs(v.uv.y-.60)<.12) color=float3(.06,.72,.92);
        } else if(v.material==6. && v.uv.x>.69) color=float3(.80,.08,.06);
        else if(v.material==7.) {
            float bars;
            color=angelPigment(float2(v.position.xy),v.tint.x,float2(.02),bars);
        }
    } else {
        opacity=smoothstep(1.25,2.,p.y);
        color=v.material<3. ? float3(.24,.19,.12) :
              v.material==11. ? float3(v.tint) :
              v.tint.y < -1.5 ? float3(.69,.10,.138) :
              v.tint.y<0. ? mix(float3(.73,.14,.18),float3(.17,.49,.12),smoothstep(.22,.58,v.tint.x)) : mix(float3(.09,.27,.065),float3(.46,.72,.18),saturate(v.uv.y-.45*v.tint.x));
    }
    color*=.56+.58*abs(dot(n,f.light.xyz));
    if(rear) opacity*=1.-smoothstep(2.,13.,p.z-rearZ);
    return {clip,float4(color*opacity,opacity)};
}
fragment float4 mirrorFragment(MirrorImage in [[stage_in]]) { return in.color; }

float3 waterMirror(float3 bg,float3 dir,constant Frame& f,texture3d<half> volume,
                   texture2d<float> mirror,texture2d<float> glass,constant AquaWaves& waves) {
    float h=waterSurfaceY-f.eyeTime.y;
    float hit=h/max(.01,dir.y);
    float3 p=f.eyeTime.xyz+dir*hit;
    float2 dx=dfdx(p.xz),dy=dfdy(p.xz);
    if(dir.y<.01 || hit<=0. || hit>=22.) return bg;
    float2 q=p.xz;
    float t=f.eyeTime.w;
    float2 slope=surfaceWaves(q,dx,dy,waves).xy;
    float3 normal=normalize(float3(-slope.x,1.,-slope.y));
    float3 reflected=reflect(dir,normal);
    // Bend only the part of the ray beyond the interface. Approximate
    // the planting by a nearer layer than the open water behind it.
    float depth=max(.5,18.-hit);
    float3 ray=dir*hit+float3(reflected.x,-reflected.y,reflected.z)*min(depth,6.);
    float2 uv=mirrorPlane(ray,f)/max(.01,mirrorDepth(ray,f))*float2(.5,-.5)+float2(.5,1.);
    constexpr sampler linear(coord::normalized,address::clamp_to_zero,filter::linear,
                             mip_filter::linear,max_anisotropy(4),lod_clamp(.55,4.));
    float4 image=mirror.sample(linear,uv);
    float pool=sunPool(q,t);
    bool white=whiteLight(f);
    float3 lamp=white?float3(.94,1.,1.):float3(.92,.91,.64);
    float3 bank=waterTint(waterSurfaceY+depth*reflected.y,f);
    bank+=smoothstep(.32,.76,-reflected.y)*(white?float3(.065,.096,.094):float3(.039,.047,.033));
    float opening=smoothstep(-.28,-.07,reflected.y);
    float light=white?mix(1.,fixture(q),.34):(.68+.64*pool);
    bank=mix(bank,lamp,opening*.65)*light;
    // The upper part of the window also reaches the eye via the ripples.
    // Start this ray at the surface; the incident segment stays straight.
    bank=mix(bank,behindGlass<false>(bank,p,reflected,f,glass),.60);
    float3 surface=bank*(1.-.82*image.a)+.82*image.rgb*(white?1.:.78);
    float crest=dot(slope,dir.xz);
    float sheen=exp(-pow(abs((crest-.041)/.017),2.));
    surface+=lamp*(.065+.19*pool)*(.38*smoothstep(.028,.082,crest)+.66*sheen);
    // At steep viewing angles the soft overhead light becomes visible
    // through the moving edge of Snell's window.
    float cosine=dot(dir,normal);
    float window=1.-1.333*1.333*(1.-cosine*cosine);
    float transmission=smoothstep(-.014,.12,window);
    float3 outside=mix(waterTint(waterSurfaceY,f),lamp,.44+.5*sqrt(saturate(window)));
    surface=mix(surface,outside*light,.93*transmission);
    float fade=(1.-smoothstep(14.,21.,hit))*smoothstep(.02,.36,h);
    return mix(bg,throughWater(surface,p,f,volume),fade*.90);
}

fragment float4 skyFragment(Sky in [[stage_in]],constant Frame& f [[buffer(1)]],
                            constant AquaWaves& waves [[buffer(3)]],
                            texture3d<half> volume [[texture(6)]],texture2d<float> mirror [[texture(7)]],
                            texture2d<float> glass [[texture(11)]]) {
    float3 dir=normalize(f.forward.xyz+in.uv.x*f.upTan.w*f.rightAspect.w*f.rightAspect.xyz+in.uv.y*f.upTan.w*f.upTan.xyz);
    if(f.lightRight.w>0.) {
        float3 end=f.eyeTime.xyz+dir*max(.1,waterInterval(f.eyeTime.xyz,dir).y);
        float sun=sunPool(end.xz,f.eyeTime.w);
        float3 sky=waterTint(end.y+.68,f)*(.97-.33*smoothstep(2.,11.,abs(end.x)));
        sky+=float3(.026,.038,.049)*sun;
        float3 back=behindGlass<true>(throughWater(sky,end,f,volume),f.eyeTime.xyz,dir,f,glass);
        return float4(f.forward.w>0.?guideBackground(back):back,1.);
    }
    float3 bg=behindGlass<true>(waterBackground(dir,f,volume),f.eyeTime.xyz,dir,f,glass);
    float3 color=waterMirror(bg,dir,f,volume,mirror,glass,waves);
    return float4(f.forward.w>0. ? guideBackground(color) : color,1.);
}

struct Mote {float4 position [[position]]; float2 uv;float opacity;float3 tint;};
vertex Mote particleVertex(uint i [[vertex_id]], uint instance [[instance_id]],constant Frame& f [[buffer(1)]],
                           texture3d<half> volume [[texture(6)]]) {
    const float2 corners[6]={float2(-1,-1),float2(1,-1),float2(-1,1),float2(1,-1),float2(1,1),float2(-1,1)};
    float s=float(instance)+1., t=f.eyeTime.w;
    float3 p=float3(hash3(float3(s,1,1))*15.-7.5, .2+hash3(float3(s,2,1))*5., hash3(float3(s,3,1))*9.-5.);
    p+=float3(.15*sin(t*.22+s),.13*sin(t*.21+s*2.),.2*cos(t*.16+s));
    float r=.004+.007*hash3(float3(s,4,1));
    float sun=sunPool(surfacePoint(p,f),t);
    float3 tint=throughWater((whiteLight(f)?float3(.83,.89,.93):float3(.76,.83,.67))*(.77+.54*sun),p,f,volume);
    float2 uv=corners[i];p+=r*(f.rightAspect.xyz*uv.x+f.upTan.xyz*uv.y);
    return {cameraClip(p,f),uv,(.11+.16*hash3(float3(s,5,1)))*(.62+1.28*sun)*(whiteLight(f)?.41:1.),tint};
}
fragment float4 particleFragment(Mote in [[stage_in]],depth2d<float,access::read> shellDepth [[texture(1)]],
                                 constant uint& foreground [[buffer(0)]]) {
    if(foregroundLayer(in.position,shellDepth)!=bool(foreground)) discard_fragment();
    float a=saturate(1.-dot(in.uv,in.uv));
    return float4(in.tint,a*in.opacity);
}

// Daylight pearling. The instance buffer contains exact leaf vertices,
// so attachment and release use the same deformation as the plant.
struct Bubble {
    float4 position [[position]];
    float2 uv;
    float3 center [[flat]];
    float light [[flat]];
    float clarity [[flat]];
    float rising [[flat]];
};
vertex Bubble bubbleVertex(uint i [[vertex_id]], uint instance [[instance_id]],
                           device const Vertex* sites [[buffer(0)]], constant Frame& f [[buffer(1)]]) {
    const float2 corners[6]={float2(-1,-1),float2(1,-1),float2(-1,1),float2(1,-1),float2(1,1),float2(-1,1)};
    Vertex v=sites[instance];
    float3 p=float3(v.position), n=float3(v.normal);
    float time=f.eyeTime.w;
    float seed=hash3(p*37.), size=hash3(p.zxy*83.+12.);
    float phase=hash3(p*56.+7.);
    bool mobile=seed<.38;
    float radius=.0075+.009*size*size;
    float flight=0.;
    if(mobile) {
        // Stagger the growth and release clocks. Allow enough time for
        // the slowest bubble to reach the surface before the next bud.
        float period=24.+32.*hash3(p*17.);
        float age=fract(time/period+phase)*period-(period-8.);
        flight=max(age,0.);
        radius=(.014+.011*size)*sqrt(saturate(1.+age/(period-8.)));
    }
    swayPlant(v,time-flight,p,n);
    n=normalize(n);
    if(v.normal.y<0.) n=-n;
    p+=normalize(n+float3(0.,.36,0.))*radius*.87;
    if(flight>0.) {
        float speed=.74+.61*size;
        float rise=speed*(flight-.09*(1.-exp(-flight/.09)));
        float drift=phase*6.28+time*.72;
        p.y+=rise;
        p.xz+=rise*.075*float2(sin(drift),cos(drift*.73))
             +.022*min(1.,rise*4.)*float2(sin(11.*rise+drift),cos(8.*rise-drift));
    }
    float depth=dot(p-f.eyeTime.xyz,f.forward.xyz);
    float surface=1.-smoothstep(waterSurfaceY-.055,waterSurfaceY,p.y);
    float blur=max(max(0.,depth-f.focus.x)*f.focus.y,
                   max(depth,0.)*nearDisk(1./max(.07,depth),f))*(2.*f.upTan.w);
    float extent=sqrt(radius*radius+blur*blur);
    float clarity=radius/max(extent,.00001);
    float2 uv=corners[i]*1.45;
    float3 q=p+extent*(f.rightAspect.xyz*uv.x+f.upTan.xyz*uv.y);
    float glint=.84+.19*sunPool(surfacePoint(p,f),time)+.12*sin(3.*time+phase*43.+p.y*6.);
    return {cameraClip(q,f),uv,p,glint*surface,clarity,saturate(flight*3.)};
}

fragment float4 bubbleFragment(Bubble in [[stage_in]],constant uint& foreground [[buffer(0)]],
                                constant Frame& f [[buffer(1)]],depth2d<float> shadow [[texture(0)]],
                                depth2d<float,access::read> shellDepth [[texture(1)]]) {
    float2 q=in.uv;
    float pixel=abs(dfdx(q.x));
    float r=length(q);
    if(r>1.44 || in.light<=0. || foregroundLayer(in.position,shellDepth)!=bool(foreground)) discard_fragment();
    float direct=shadowAt(in.center,1.,f,shadow);
    float light=in.light*(.56+.44*direct);
    // A clear window surrounded by the totally reflecting outer zone
    // of the air/water interface. The upper rim catches the fixture,
    // while the lower one picks up the planted bank.
    float2 key=normalize(float2(dot(f.light.xyz,f.rightAspect.xyz),dot(f.light.xyz,f.upTan.xyz))+.0001);
    float top=dot(q,key);
    float across=q.x*key.y-q.y*key.x;
    float aa=min(.42,.52*pixel);
    float edge=1.-smoothstep(.97-aa,1.01+aa,r);
    float rim=smoothstep(.67-aa,.80+aa,r);
    // Reflect a broken green canopy below the waterline. Keep the
    // small, hard reflection of the lamp separate from the sky.
    float z=sqrt(saturate(1.-r*r));
    float3 ray=2.*z*(q.x*f.rightAspect.xyz+q.y*f.upTan.xyz-z*f.forward.xyz)+f.forward.xyz;
    float leaves=noise3(6.*ray+in.center*3.);
    float3 bank=mix(float3(.09,.18,.065),float3(.66,.88,.39),leaves);
    bank=mix(bank,float3(.28,.47,.48),.63*in.rising);
    float3 reflection=mix(bank,float3(.022,.049,.066),smoothstep(-.7,.05,ray.y+.23*leaves));
    reflection=mix(reflection,float3(.46,.68,.85),smoothstep(.57,.98,ray.y));
    float2 lamp=float2(across+.14,top-.59);
    float spec=exp(-dot(lamp*float2(69.,115.),lamp)/(1.+10.*pixel*pixel));
    float silver=exp(-90.*(r-.88)*(r-.88))*(.32+.58*abs(top));
    float3 color=reflection+float3(1.4,1.46,1.5)*spec+silver*.57;
    float alpha=.14+.72*rim+.86*spec+.35*smoothstep(.2,.65,top);
    // Integrate unresolved highlights into a single soft glimmer.
    float soft=max(smoothstep(.14,.72,pixel),1.-in.clarity);
    color=mix(color,float3(.93,1.,1.08),soft);
    alpha=mix(saturate(alpha)*edge,exp(-1.17*r*r)*min(1.,2.4/(pixel*pixel)),soft);
    return float4(color,saturate(alpha*light)*in.clarity*in.clarity);
}
