// The Metal stages forward constant buffers explicitly. In SM5 these
// names refer directly to the bound Model buffer, including dynamic indices.
#ifdef __METAL_VERSION__
#define POSE_PARAMS , constant AquaPose *poses
#define POSE_ARGS , poses
#define CRAWLER_PARAMS , constant AquaFeet& feet,constant AquaPlates& plates
#define CRAWLER_ARGS , feet,plates
#else
#define POSE_PARAMS
#define POSE_ARGS
#define CRAWLER_PARAMS
#define CRAWLER_ARGS
#endif
// Bindings and deformation in model and world space. Camera projection is host-specific.
float3 trunkTangent(AquaVertex a POSE_PARAMS){
    uint j=uint(a.jawGill.x);
    return mix(poses[j].attitude.xyz,poses[j+1].attitude.xyz,a.jawGill.y);
}
// For each trunk frame the unused lanes hold the two local P2–14
// transforms (appendage/flex.rs). P1 and the socket are in head space.
struct LimbPose { float3 p,n; };
LimbPose appendagePose(float3 p,float3 n,uint joint,uint bone POSE_PARAMS) {
    if(bone==0){ LimbPose rest={p,n}; return rest; }
    AquaPose j=poses[joint+bone-1];
    bool right=p.z>0.;
    float4 q=right ? j.pelvic : j.breathing;
    float3 shift=right ? float3(j.attitude.w,j.gaze.zw) : float3(j.center.w,j.gaze.xy);
    LimbPose moved={p+2.*cross(q.xyz,cross(q.xyz,p)+q.w*p)+shift,
            n+2.*cross(q.xyz,cross(q.xyz,n)+q.w*n)};
    return moved;
}
// A curved centreline shortens the skin on the inside of the bend.
// Project the change of tangent onto this point's radial offset. The
// 20.67 mm joint spacing is shared with life/spine.rs. Keep the lobe
// seams (below the axis), collar and fan exactly on their rigid frames.
float flexCuticle(AQUA_INOUT(float3) p,AQUA_INOUT(float3) n,float u,float3 bend,float3 tangent){
    float3 side=normalize(cross(tangent,float3(0,1,0)));
    float3 radial=side*p.z+cross(side,tangent)*p.y;
    float shortening=dot(bend,radial)*(12./.248);
    float mask=smoothstep(.0,.007,p.y)*smoothstep(.38,.92,u)*(1.-smoothstep(12.08,12.62,u));
    float strain=mask*clamp(shortening*7.,-1.,1.);
    // Lift the trough on the taut side. On the inner arc, gather its
    // margins into a low roll. Apply the same slope to the axial normal.
    float q=u-round(u);
    float groove=exp(-85.*q*q);
    float roll=exp(-21.*q*q);
    float pinch=max(0.,strain);
    float trough=.00049*pinch+.00054*min(0.,strain);
    float swell=.00029*pinch;
    float h=swell*roll-trough*groove;
    p.yz+=normalize(p.yz)*h;
    n.x+=q*(170.*trough*groove-42.*swell*roll)*(12./.248);
    return strain;
}
// After skinning, the appendage no longer needs its joint indices. Pass
// the section diameter to the fragment stage in their place.
float2 materialUV(AquaVertex a){
    return a.material==ShoreAppendage ? float2(a.motion,a.uv.y) : float2(a.uv);
}
// Pikaia, shared by the puddle and the isolated specimen. The median
// folds, gut and cord follow the same travelling wave as the myomeres.
// 0 = free. Between interception and seating the tail, time advances
// from 0 to 1. From 1 to 2 the fraction past the oral rim drives motion.
void pikaiaPose(AQUA_INOUT(float3) p,AQUA_INOUT(float3) n,float2 uv,float time,float id,float transfer){
    float u=saturate(uv.x),length=.034*(1.-.095*id);
    float held=smoothstep(0.,.115,transfer);
    float phase=time*16.2+1.8*id+.74*sin(4.1*time+id)-7.6*u;
    float power=.74+.26*sin(3.72*time+1.2*id);
    float roll=.19*sin(phase*.5-.5);
    float swallowed=saturate(transfer-1.);
    float remaining=1.-u-swallowed;
    float open=mix(1.,smoothstep(0.,.126,remaining),smoothstep(0.,.06,swallowed));
    // Switch off the travelling wave on restraint. Two short escape
    // efforts and a weaker recoil bend the free ends around the grip.
    float strain=0.;
    if(transfer>0.){
        float t=transfer;
        float kick=smoothstep(.035,.145,t)-smoothstep(.16,.25,t);
        float counter=smoothstep(.16,.285,t)-smoothstep(.30,.435,t);
        float recoil=smoothstep(.46,.61,t)-smoothstep(.62,.755,t);
        float last=smoothstep(.68,.79,t)-smoothstep(.81,.96,t);
        float effort=.88+.12*cos(time*1.09+id*3.4);
        strain=(1.15*kick-.94*counter+.89*recoil-.49*last)*effort;
        roll=mix(roll,.84+.41*strain+.39*smoothstep(.42,.85,t),held);
    }
    float2x2 twist=float2x2(cos(roll),sin(roll),-sin(roll),cos(roll));
    p.yz=applyBasis(twist,p.yz);
    n.yz=applyBasis(twist,n.yz);
    float wave=power*(1.-held);
    float envelope=(.009+.018*u+.078*u*u)*wave;
    float slope=7.6*envelope*cos(phase)-(.018+.156*u)*wave*sin(phase);
    float c=rsqrt(1.+slope*slope);
    p.xz=float2(p.x-slope*c*p.z,p.z*c+length*envelope*sin(phase));
    p.y+=length*.011*u*u*sin(phase*.5+.5)*(1.-held);
    n.xz=c*float2(n.x-slope*n.z,slope*n.x+n.z);
    if(transfer>0.){
        // Bend along an arc, shortening the projected span as the
        // ends curl. A braced middle cannot propel the prey forward.
        float x=.5-u;
        float angle=2.*x*strain;
        float sn=sin(angle),cs=cos(angle);
        float arc=length*x*(1.-angle*angle*(1./6.-angle*angle/120.));
        float bow=.5*length*x*angle*(1.-angle*angle/12.);
        p.xz+=float2(arc-length*x-sn*p.z,bow+(cs-1.)*p.z);
        n.xz=float2(cs*n.x-sn*n.z,sn*n.x+cs*n.z);
        // Curve the last few mm down over the rim. As suction takes
        // over the trailing head is pulled straight, then disappears.
        float seat=smoothstep(.76,1.,transfer);
        float exposed=max(0.,remaining);
        float lip=seat*exp(-exposed*12.);
        p.x-=length*(min(1.-u,swallowed)+.034*(seat-lip));
        p.y-=length*.082*(seat-lip);
        // The pinned span bows under compression. Let it flick back
        // once as the combs release. Both ends stay on their supports.
        float flex=seat*(.32-.68*smoothstep(1.02,1.26,transfer));
        p.z+=length*flex*exposed*u;
        float tangent=flex*(u-exposed);
        n.xz=normalize(float2(1.,tangent)).x*float2(n.x-tangent*n.z,n.z+tangent*n.x);
        p.yz*=open;
        float2 edge=normalize(float2(1.-.408*lip,-.984*lip));
        n.xy=float2(dot(n.xy,float2(edge.x,-edge.y)),dot(n.xy,edge.yx));
    }
    if((uv.y>1.5 && uv.y<3.5) || uv.y>5.5){
        float tip=uv.y<2.5 || uv.y>5.5 ? smoothstep(.0002,.002,abs(p.y)) : smoothstep(.0009,.0024,p.y);
        p.z+=length*.005*tip*sin(phase*.5+1.4+uv.x*31.)*open;
    }
}
float4 preySlot(AquaPose prey,uint i){
    return i==0 ? prey.center : i==1 ? prey.attitude : prey.breathing;
}
// A trilobite limb carries a slot in uv.x and weight along the branch in uv.y.
// The two passes and the stationary mount sample identical joint targets.
void trilobiteLimb(AQUA_INOUT(float3) p,AQUA_INOUT(float3) n,AquaVertex a,AquaPose pose CRAWLER_PARAMS){
    uint slot=uint(a.uv.x);
    float u=a.uv.y;
    float t=pose.breathing.y,guard=pose.attitude.w;
    if(slot<AquaTips){
        float4 toe=feet.tips[uint(a.animal)-AquaSwimWakes][slot];
        float hinge=4.*u*(1.-u);
        float3 delta=toe.xyz*u;
        // Fold at the knee on the recovery stroke. Retain full travel
        // at the claw and none at the body, including while climbing.
        delta.y+=hinge*(.61*toe.w-.17*toe.y);
        delta.z+=sign(p.z)*hinge*(.31*toe.y-.72*toe.w);
        // Fold the distal articles inward under the gills. Keep
        // both the root and the individual claw targets unchanged.
        delta.z-=.47*hinge*toe.z*guard;
        p+=.001*delta;
    }else if(slot<2*AquaTips){
        float beat=sin(4.8*t-.51*float(slot/2)+sign(p.z)*.32);
        p.y+=.00037*beat*u*(.31+a.motion*.69)*(1.-.72*guard);
    }else{
        uint j=slot-2*AquaTips;
        uint crawler=uint(a.animal)-AquaSwimWakes;
        float x=u*float(AquaProbeNodes);
        uint k=min(uint(x),uint(AquaProbeNodes-1));
        float h=x-float(k);
        float4 b=k==0 ? float4(0,0,0,0) : plates.probes[crawler][j][k-1],c=plates.probes[crawler][j][k];
        float4 prev=k==0 ? -c : k==1 ? float4(0,0,0,0) : plates.probes[crawler][j][k-2];
        float4 next=k+1<AquaProbeNodes ? plates.probes[crawler][j][k+1] : 2.*c-b;
        float4 d=mix(b,c,h*h*(3.-2.*h))+.5*h*(1.-h)*((1.-h)*(c-prev)-h*(next-b));
        float cs=cos(d.w),sn=sin(d.w);
        float2x2 turn=float2x2(cs,sn,-sn,cs);
        float2 axis=float2((j<2?1.:-1.)*(.0317+.0521*u-.0022*u*u),a.motion);
        p.xz=axis+applyBasis(turn,(p.xz-axis));
        n.xz=applyBasis(turn,n.xz);
        p+=d.xyz*.001;
    }
}

// Rigid shell plates share their frame with the attached limb roots.
// Only the continuous soft underside interpolates neighbouring frames.
void trilobitePose(AQUA_INOUT(float3) p,AQUA_INOUT(float3) n,AquaVertex a,AquaPose pose CRAWLER_PARAMS){
    if(a.material==ShoreTrilobiteLimb)trilobiteLimb(p,n,a,pose CRAWLER_ARGS);
    uint id=uint(a.animal)-AquaSwimWakes, i=uint(a.jawGill.x);
    float4 rigid=plates.frames[id][i];
    if(a.jawGill.y>0.)rigid=mix(rigid,plates.frames[id][i+1],a.jawGill.y);
    float2x2 pitch=float2x2(rigid.x,rigid.y,-rigid.y,rigid.x);
    p.xy=applyBasis(pitch,p.xy)+rigid.zw*.001;
    n.xy=applyBasis(pitch,n.xy);
}

#ifdef __METAL_VERSION__
Surface deform(AquaVertex a,constant AquaPose *poses,constant AquaFrame& f,
               constant AquaFeet *feet=nullptr,constant AquaPlates *plates=nullptr){
#else
Surface deform(AquaVertex a){
#endif
    float3 p=a.position,n=a.normal;
    float3 local=p;
    float compression=0.;
    half3 trunkAxis=half3(1,0,0);
    if(a.animal>=0.){
        AquaPose pose=poses[uint(a.animal)];
        float3 along=pose.attitude.xyz;
        float3 up=float3(0,1,0);
        float t=pose.breathing.x;
        float3 offset=0.;
        if(a.material==ShorePikaia){
            uint i=uint(a.motion);
            float4 swimmer=preySlot(pose,i);
            float yaw=pose.pelvic[i],pitch=pose.gaze[i];
            along=float3(cos(yaw)*cos(pitch),sin(pitch),sin(yaw)*cos(pitch));
            // Keep a stable basis even as the animal dives into the bed.
            up=float3(-cos(yaw)*sin(pitch),cos(pitch),-sin(yaw)*sin(pitch));
            float feed=swimmer.w;
            pose.center=float4(swimmer.xyz,feed<0. ? 0. : 1.);
            pikaiaPose(p,n,float2(a.uv),f.eyeTime.w,float(i),feed);
        }else if(pose.breathing.w>0.5){
            up=pose.pelvic.xyz;
#ifdef __METAL_VERSION__
            if(feet && plates)trilobitePose(p,n,a,pose,*feet,*plates);
#else
            trilobitePose(p,n,a,pose);
#endif
        } else {
            // A travelling wave beginning at the front lobes. The return
            // stroke folds each trailing edge in towards the body.
            float u=saturate((.125-p.x)*3.3);
            // The fan flexes as one surface. Fade the phase difference
            // through its centre so the median blade never tears in two.
            bool tail=a.material==ShoreTailBlade || a.material==ShoreTailRoot;
            float lateral=tail ? clamp(p.z*23.,-1.,1.) : sign(p.z);
            float steer=mix(pose.gaze.w,pose.gaze.y,u);
            float phase=t-pose.gaze.x*u+lateral*(.10-1.28*steer);
            // Same travelling envelope and inside/outside bias as gait.rs.
            uint j=min(uint(3.*u),2u);
            float power=mix(pose.pelvic[j],pose.pelvic[j+1],3.*u-float(j));
            // Swimmer w is a brief trim stroke in [-.38,.38].
            // Crawlers use the separate marker 1 above.
            float turn=lateral*(steer+pose.breathing.w);
            float outer=smoothstep(.12,.79,-turn);
            float inner=smoothstep(.12,.77,turn);
            float recovery=smoothstep(.04,.38,lateral*(pose.gaze.y-pose.gaze.w));
            float fold=inner*(1.-.85*recovery);
            power+=.91*(1.10-power)*outer-.97*power*fold;
            float lift=power*(sin(phase)+.22*sin(2.*phase));
            // A slight opening of the inner rim at handoff, followed by
            // a short inward pulse. The outer seam stays fixed.
            if(a.material==ShoreMouth){
                float t=preySlot(poses[uint(a.motion)],uint(a.animal)).w;
                float2 r=p.xz-float2(.123,0.);
                float inlet=(1.-smoothstep(.002,.0068,length(r)));
                float part=smoothstep(.82,1.,t)-smoothstep(1.1,1.25,t);
                float pull=smoothstep(1.13,1.42,t)-smoothstep(1.45,1.97,t);
                p.xz+=r*inlet*(.14*part+.19*pull);
                p.y+=inlet*(.00065*pull-.00028*part);
            }
            float motion=(a.material==ShoreAppendage || a.material==ShoreMouth) ? 0. : a.motion;
            float flap=motion*.0215;
            if(a.material==ShoreLobeRoot){
                // Both the body seam (0) and membrane seam (1) stay closed.
                // Lift shortens and thickens the fleshy part of the lobe.
                float r=a.uv.y*4.;
                float swell=6.75*r*(1.-r)*(1.-r)*sin(3.14159265*a.uv.x);
                p.y+=sign(n.y)*.0011*lift*swell*saturate(abs(p.z)*24.);
                n.z+=sign(p.z)*.24*(2.*r-1.)*swell*lift;
            }
            float cup=.12*power*max(0.,cos(phase));
            if(pose.gaze.z>0. && (a.material==ShoreLobeRoot || a.material==ShoreLobeBlade)){
                // Sand start, matching rest::Launch::rim. Fold the rim
                // on recovery and spread it out on the pressure stroke.
                float age=pose.breathing.z-.52*u-.012*lateral;
                float first=smoothstep(0.,.30,age);
                float press=smoothstep(.30,.56,age);
                float reload=smoothstep(.56,.94,age);
                float second=smoothstep(.94,1.22,age);
                float end=smoothstep(1.22,1.51,age);
                float weight=pose.gaze.z;
                float rim=1.14*first-1.47*press+1.22*reload-1.51*second+.62*end;
                float blend=weight*(first-end);
                lift=lift*(1.-blend)+weight*rim;
                cup=cup*(1.-blend)+weight*(.19*(first-press)+.145*(reload-second));
            }
            p.y+=flap*lift;
            p.z*=1.-motion*cup;
            if(tail) {
                // Bank the whole fan into a turn, holding the insertion fixed.
                float fan=pose.gaze.y*(motion/.24);
                p.y-=.065*fan*p.z;
                p.z+=.012*fan;
                n.z+=.065*fan*n.y;
                n.x+=motion*.44*lift;
            }
            else {
                // Feather the resting blades and cup the loaded outer rim.
                // Both sides of each membrane share the insertion weight.
                float rim=motion*motion;
                p.z*=1.-rim*(.14*fold+.035*outer);
                p.y+=rim*(.003*fold+.002*outer);
                n.z-=lateral*(motion*.46*lift+rim*(.19*fold+.12*outer));
            }
            // Asase uses jawGill for the two adjacent trunk frames and
            // their blend. The head and tail continue the end frames.
            uint joint=uint(a.jawGill.x);
            float blend=a.jawGill.y;
            if(a.material==ShoreAppendage){
                uint bone=uint(a.uv.x);
                LimbPose lo=appendagePose(p,n,joint,bone POSE_ARGS);
                if(a.uv.y>0.){
                    LimbPose hi=appendagePose(p,n,joint,bone+1 POSE_ARGS);
                    lo.p=mix(lo.p,hi.p,a.uv.y);
                    lo.n=normalize(mix(lo.n,hi.n,a.uv.y));
                }
                p=lo.p;
                n=lo.n;
            }
            float3 tangent=trunkTangent(a POSE_ARGS);
            if(a.material==ShoreCuticle && a.uv.x>0. && a.uv.x<13. && p.y>0.){
                float3 bend=poses[joint].attitude.xyz-poses[joint+1].attitude.xyz;
                compression=flexCuticle(p,n,a.uv.x,bend,normalize(tangent));
            }
            offset=mix(poses[joint].center.xyz,poses[joint+1].center.xyz,blend)+p.x*tangent;
            along=normalize(tangent);
            // Roll the entire cross-section, including eyes and limbs,
            // around the bent spine. Positive yaw lowers the +Z flank.
            float bank=.094*pose.gaze.y*abs(pose.gaze.y);
            float c=cos(bank),s=sin(bank);
            float2x2 roll=float2x2(c,s,-s,c);
            p.yz=applyBasis(roll,p.yz);
            n.yz=applyBasis(roll,n.yz);
            p.x=0.;
        }
        float3 side=normalize(cross(along,up));
        up=cross(side,along);
        float3x3 basis=float3x3(cross(up,side),up,side);
        trunkAxis=half3(basis[0]);
        p=pose.center.xyz+(offset+applyBasis(basis,p))*pose.center.w;
        n=applyBasis(basis,n);
    }
    Surface result={float4(0,0,0,0),p,n,float3(a.tint),local,materialUV(a),a.material,half4(float4(float3(a.normal),a.animal)),half(compression),trunkAxis};
    return result;
}
#undef POSE_PARAMS
#undef POSE_ARGS
#undef CRAWLER_PARAMS
#undef CRAWLER_ARGS
