// 朝の浅瀬. RGB is scene-referred daylight in display-like units. Alpha
// carries height (metres) in the direct view and coverage in the mirror.
struct Surface {
    float4 clip [[position]];
    float3 world,normal;
    // MSAA can cover a subpixel spine or fan without covering the pixel
    // centre. Extrapolating there can turn the diameter negative and
    // amplify transmitted light. Keep both pigment and section data
    // inside the triangle, leaving position derivatives centre-based.
    float3 tint [[centroid_perspective]];
    float3 local;
    float2 uv [[centroid_perspective]];
    float kind [[flat]];
    half4 restNormalId;
    half compression;
    half3 trunkAxis;
};
// Clip only the reflection pass at the waterline. Metal consumes this
// distance during rasterization, before the Surface fragment inputs.
struct MirrorSurface {
    float4 clip [[position]];
    float3 world,normal,tint,local;
    float2 uv;
    float kind [[flat]];
    half4 restNormalId;
    half compression;
    half3 trunkAxis;
    float cut [[clip_distance]] [1];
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
// Reversed floating-point depth keeps centimetres distinct at the far
// balconies, even with a near plane close enough to inspect the puddles.
constant float depthScale=.015;
// Keep the outermost roofs in range from either end of the walk.
constant float depthBias=depthScale/400.;
float4 project(float3 p,constant AquaFrame& f) {
    float3 d=p-f.eyeTime.xyz;
    float z=dot(d,f.forward.xyz);
    return float4(dot(d,f.rightAspect.xyz)/(f.rightAspect.w*f.upTan.w),
                  dot(d,f.upTan.xyz)/f.upTan.w,depthScale-depthBias*z,z);
}
// Shear sun space so the shadow map's horizontal axes stay aligned with
// the pavement. High posts cast into the same map as the tiny swimmer.
float3 shadowPosition(float3 p,constant AquaFrame& f) {
    float2 xz=p.xz-p.y*f.light.xz/f.light.y;
    return float3((xz-f.lightRight.xz)/f.lightRight.w,0.94-p.y*.091);
}
float3 trunkTangent(AquaVertex a,constant AquaPose *poses){
    uint j=uint(a.jawGill.x);
    return mix(poses[j].attitude.xyz,poses[j+1].attitude.xyz,a.jawGill.y);
}
// For each trunk frame the unused lanes hold the two local P2–14
// transforms (appendage/flex.rs). P1 and the socket are in head space.
struct LimbPose { float3 p,n; };
LimbPose appendagePose(float3 p,float3 n,constant AquaPose *frames,uint bone) {
    if(bone==0)return {p,n};
    constant AquaPose& j=frames[bone-1];
    bool right=p.z>0.;
    float4 q=right ? j.pelvic : j.breathing;
    float3 shift=right ? float3(j.attitude.w,j.gaze.zw) : float3(j.center.w,j.gaze.xy);
    return {p+2.*cross(q.xyz,cross(q.xyz,p)+q.w*p)+shift,
            n+2.*cross(q.xyz,cross(q.xyz,n)+q.w*n)};
}
// A curved centreline shortens the skin on the inside of the bend.
// Project the change of tangent onto this point's radial offset. The
// 20.67 mm joint spacing is shared with life/spine.rs. Keep the lobe
// seams (below the axis), collar and fan exactly on their rigid frames.
float flexCuticle(thread float3& p,thread float3& n,float u,float3 bend,float3 tangent){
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
void pikaiaPose(thread float3 &p,thread float3 &n,float2 uv,float time,float id,float transfer){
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
    p.yz=twist*p.yz;
    n.yz=twist*n.yz;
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
void trilobiteLimb(thread float3& p,thread float3& n,AquaVertex a,AquaPose pose,
                    constant AquaFeet& feet,constant AquaPlates& plates){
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
        constant float4 *nodes=plates.probes[uint(a.animal)-AquaSwimWakes][j];
        float x=u*float(AquaProbeNodes);
        uint k=min(uint(x),uint(AquaProbeNodes-1));
        float h=x-float(k);
        float4 b=k==0 ? float4(0) : nodes[k-1],c=nodes[k];
        float4 prev=k==0 ? -c : k==1 ? float4(0) : nodes[k-2];
        float4 next=k+1<AquaProbeNodes ? nodes[k+1] : 2.*c-b;
        float4 d=mix(b,c,h*h*(3.-2.*h))+.5*h*(1.-h)*((1.-h)*(c-prev)-h*(next-b));
        float cs=cos(d.w),sn=sin(d.w);
        float2x2 turn=float2x2(cs,sn,-sn,cs);
        float2 axis=float2((j<2?1.:-1.)*(.0317+.0521*u-.0022*u*u),a.motion);
        p.xz=axis+turn*(p.xz-axis);
        n.xz=turn*n.xz;
        p+=d.xyz*.001;
    }
}

// Rigid shell plates share their frame with the attached limb roots.
// Only the continuous soft underside interpolates neighbouring frames.
void trilobitePose(thread float3& p,thread float3& n,AquaVertex a,AquaPose pose,
                   constant AquaFeet& feet,constant AquaPlates& plates){
    if(a.material==ShoreTrilobiteLimb)trilobiteLimb(p,n,a,pose,feet,plates);
    uint id=uint(a.animal)-AquaSwimWakes, i=uint(a.jawGill.x);
    float4 rigid=plates.frames[id][i];
    if(a.jawGill.y>0.)rigid=mix(rigid,plates.frames[id][i+1],a.jawGill.y);
    float2x2 pitch=float2x2(rigid.x,rigid.y,-rigid.y,rigid.x);
    p.xy=pitch*p.xy+rigid.zw*.001;
    n.xy=pitch*n.xy;
}

Surface deform(AquaVertex a,constant AquaPose *poses,constant AquaFrame& f,
               constant AquaFeet *feet=nullptr,constant AquaPlates *plates=nullptr){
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
            if(feet && plates)trilobitePose(p,n,a,pose,*feet,*plates);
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
                LimbPose lo=appendagePose(p,n,poses+joint,bone);
                if(a.uv.y>0.){
                    LimbPose hi=appendagePose(p,n,poses+joint,bone+1);
                    lo.p=mix(lo.p,hi.p,a.uv.y);
                    lo.n=normalize(mix(lo.n,hi.n,a.uv.y));
                }
                p=lo.p;
                n=lo.n;
            }
            float3 tangent=trunkTangent(a,poses);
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
            p.yz=roll*p.yz;
            n.yz=roll*n.yz;
            p.x=0.;
        }
        float3 side=normalize(cross(along,up));
        up=cross(side,along);
        float3x3 basis=float3x3(cross(up,side),up,side);
        trunkAxis=half3(basis[0]);
        p=pose.center.xyz+(offset+basis*p)*pose.center.w;
        n=basis*n;
    }
    // Static enamel faces carry the signed station number.
    // Static vertices also keep the lateral road coordinate and heights
    // above the verge for edge wear, soil and the pole's texture wrap.
    if(a.material==ShoreBark)local=float3(float2(a.uv),a.motion);
    if(a.material==ShoreEnamel || a.material==ShorePavement)local.x=a.motion;
    if(a.material==ShorePavement)local.yz=a.jawGill;
    if(a.material==ShoreSoil || a.material==ShorePole || a.material==ShoreSteel || a.material==ShoreManhole)local.y=a.motion;
    return {float4(0),p,n,float3(a.tint),local,materialUV(a),a.material,half4(float4(float3(a.normal),a.animal)),half(compression),trunkAxis};
}
// xy is the quick bending of herbaceous stems, zw the slower response
// of woody sprays. Apply once in the same space for sun, mirror and eye.
constant float2 windSpan=float2(32.,48.);
Surface streetPose(AquaVertex a,constant AquaPose *poses,constant AquaFrame& f,
                   texture2d<half> wind,constant AquaFeet *feet=nullptr,constant AquaPlates *plates=nullptr){
    Surface v=deform(a,poses,f,feet,plates);
    float k=a.material;
    if(!shoreWind(k))return v;
    float2 anchor=a.jawGill;
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    float4 bend=float4(wind.sample(s,.5+anchor/windSpan,level(0.)));
    float t=f.eyeTime.w;
    float3 p=v.world;
    if(k==ShoreSprig){
        // Atlas tile 2 is a woody crown. Both crossed faces of a clump
        // lean together, with no displacement along the bottom edge.
        bool woody=a.uv.x<.5 && a.uv.y>.5;
        float2 lean=woody?.030*bend.zw:.085*bend.xy;
        v.world.xz+=lean*a.motion;
    }else if(k==ShoreButterbur){
        // Small-angle rotation around the butterbur root. Give each
        // leaf a slightly different load according to its reach.
        float2 arm=p.xz-anchor;
        float flex=sin(8.*t+dot(p,float3(8.,6.,-7.)));
        float2 lean=(.053+.012*flex)*bend.xy+.024*bend.zw;
        v.world.xz+=lean*a.motion;
        v.world.y-=dot(lean,arm);
        v.normal.y-=dot(lean,v.normal.xz);
        v.normal.xz+=lean*v.normal.y;
    }else{
        if(k!=ShoreShootLeaf)v.world.xz+=.026*bend.zw*a.motion;
        if(k!=ShoreTwig){
            // The blade flutters about the petiole before the shoot bends.
            float u=a.uv.y;
            float phase=dot(p,float3(5.,7.,4.));
            float flutter=.68*sin(10.7*t+phase)+.32*sin(16.3*t-1.6*phase);
            float load=.045+length(bend.xy);
            float tilt=load*flutter*u;
            v.world.y+=.010*tilt*u;
            v.normal.x+=.16*tilt;
            if(k==ShoreShootLeaf)v.world.xz+=.004*bend.xy*u;
        }
    }
    return v;
}

// The same light path in mm drives backlighting and the shadow on the bed.
// Limit grazing paths through curved tissue at the resolution of the mesh.
float lobePath(float span,float incidence){
    return mix(9.,.56,smoothstep(.04,.63,span))/max(.38,abs(incidence));
}
vertex float4 sunVertex(uint id [[vertex_id]],texture2d<half> wind [[texture(0)]],device const AquaVertex* mesh [[buffer(0)]],
                        constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]],constant AquaFeet& feet [[buffer(4)]],
        constant AquaPlates& plates [[buffer(5)]]) {
    AquaVertex a=mesh[id];
    // Keep Pikaia in the depth map even though it shares the blended draw.
    if(freeBlade(a.material))return float4(0,0,-1,1);
    float3 q=shadowPosition(streetPose(a,poses,f,wind,&feet,&plates).world,f);
    // The street's 2.4 mm receiver bias can swallow the entire shadow
    // under a wet leaf. Recover 1.6 mm without displacing it laterally.
    if(a.material==ShoreLitter)q.z-=.091*.0016;
    return float4(q,1.);
}

// Same sun shear as shadowPosition, relative to the swimmer, in model metres.
// Leave room for the pitched fan and the filter on both sides of each tile.
constant float filmExtent=.76;
float2 filmUV(float3 d,constant AquaFrame& f){
    return .5+(d.xz-d.y*f.light.xz/f.light.y)/filmExtent;
}
struct MembraneVertex {
    float4 clip [[position]];
    float span,incidence,height;
};
vertex MembraneVertex membraneVertex(uint id [[vertex_id]],device const AquaVertex* mesh [[buffer(0)]],
                       constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]]){
    AquaVertex a=mesh[id];
    if(!freeBlade(a.material))return {float4(0,0,-1,1),0.,0.,0.};
    Surface v=deform(a,poses,f);
    float4 center=poses[uint(a.animal)].center;
    float3 d=(v.world-center.xyz)/center.w;
    float2 uv=filmUV(d,f);
    uv.x=(uv.x+a.animal)/float(AquaSwimWakes);
    return {float4(uv*float2(2.,-2.)+float2(-1.,1.),0.,1.),
            v.uv.y,dot(normalize(v.normal),f.light.xyz),d.y};
}
fragment half2 membraneDepth(MembraneVertex v [[stage_in]]){
    // Green-channel extinction of transmittedLight. Store the weighted
    // mean height as a moment to reject receivers above the membrane.
    float tau=.29*lobePath(v.span,v.incidence);
    return half2(tau,tau*v.height);
}

float filmTransmission(float2 uv,float height,uint tile,texture2d<half> film){
    uv.x=(uv.x+float(tile))/float(AquaSwimWakes);
    constexpr sampler tap(coord::normalized,filter::linear);
    // Broaden the footprint as the animal leaves the bottom.
    float spread=clamp(.00078-.005*height,.00078,.0018)/filmExtent;
    float2 step=spread*float2(1./float(AquaSwimWakes),1.);
    float2 sum=float2(film.sample(tap,uv+step,level(0)).rg+film.sample(tap,uv-step,level(0)).rg
                    +film.sample(tap,uv+float2(step.x,-step.y),level(0)).rg
                    +film.sample(tap,uv+float2(-step.x,step.y),level(0)).rg);
    float gap=sum.y/max(.0001,sum.x)-height;
    return exp2(-.25*sum.x*smoothstep(0.,.004,gap));
}

// Soft occlusion of ambient light, directly below the animal even when
// its cast shadow is displaced towards the far wall of the hollow.
float bellyContact(float3 p,constant AquaSwimmerShadow& body){
    float nearest=1.;
    float4 foot=body.belly[0];
    for(int j=1;j<AquaBellyStations;j++){
        float4 a=body.belly[j-1],b=body.belly[j];
        float2 axis=b.xz-a.xz;
        float t=saturate(dot(p.xz-a.xz,axis)/max(1.e-7,dot(axis,axis)));
        float4 q=mix(a,b,t);
        float2 offset=p.xz-q.xz;
        float r2=dot(offset,offset);
        if(r2<nearest){ nearest=r2; foot=q; }
    }
    float gap=max(0.,foot.y-p.y);
    float width=1.48*foot.w+.48*gap;
    float fade=1.-smoothstep(.06,.11,gap/body.center.w);
    return .44*fade*exp2(-nearest/(width*width)-1.85*gap/foot.w);
}
float swimmerLighting(float3 p,constant AquaFrame& f,constant AquaSwimmerShadow *swimmers,
                       texture2d<half> film,bool bed,thread float& shadow){
    // There is one swimmer per hollow. Their sub-metre light maps
    // are disjoint, so only the nearest can affect this receiver.
    uint tile=0;
    float nearest=1.;
    for(uint i=0;i<AquaSwimWakes;i++){
        float2 offset=p.xz-swimmers[i].center.xz;
        float r2=dot(offset,offset);
        if(r2<nearest){ nearest=r2; tile=i; }
    }
    if(nearest>=1.)return 1.;
    constant AquaSwimmerShadow& body=swimmers[tile];
    float3 d=(p-body.center.xyz)/body.center.w;
    float2 uv=filmUV(d,f);
    if(all(abs(uv-.5)<.49) && shadow<1.){
        // Match the falloff at the edge of the main sun map.
        float2 q=abs(shadowPosition(p,f).xy);
        float edge=smoothstep(.90,.996,max(q.x,q.y));
        float pass=filmTransmission(uv,d.y,tile,film);
        shadow+=(1.-shadow)*(1.-pass)*(1.-edge);
    }
    if(bed && abs(d.y)<.20 && dot(d.xz,d.xz)<.09)
        return 1.-bellyContact(p,body);
    return 1.;
}
vertex MirrorSurface mirrorVertex(uint id [[vertex_id]],texture2d<half> wind [[texture(0)]],device const AquaVertex* mesh [[buffer(0)]],
                           constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]]) {
    Surface o=streetPose(mesh[id],poses,f,wind);
    o.clip=project(o.world*float3(1,-1,1),f);
    return {o.clip,o.world,o.normal,o.tint,o.local,o.uv,o.kind,o.restNormalId,o.compression,o.trunkAxis,{o.world.y}};
}
float4 submergedClip(float3 p,constant AquaFrame& f){
    // Apparent depth of the submerged geometry at a flat air-water interface.
    float mu=abs(normalize(f.eyeTime.xyz-p).y);
    p.y*=p.y<0.?mu*rsqrt(.7778+mu*mu):1.;
    return project(p,f);
}
vertex Surface worldVertex(uint id [[vertex_id]],texture2d<half> wind [[texture(0)]],device const AquaVertex* mesh [[buffer(0)]],
                           constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]],constant AquaFeet& feet [[buffer(4)]],
        constant AquaPlates& plates [[buffer(5)]]) {
    Surface o=streetPose(mesh[id],poses,f,wind,&feet,&plates);
    o.clip=submergedClip(o.world,f);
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
float3 noise3(float2 p) {
    float2 c=floor(p),a=fract(p);
    a=a*a*(3.-2.*a);
    return mix(mix(random3(c),random3(c+float2(1,0)),a.x),
               mix(random3(c+float2(0,1)),random3(c+1.),a.x),a.y);
}
float noise(float2 p) {
    return noise3(p).x;
}
float fbm(float2 p) {
    return .56*noise(p)+.27*noise(float2(p.y,-p.x)*2.13+7.1)+.17*noise(p*4.57);
}
// A handful of translucent eddies carry fine sediment. Heavier grains
// follow shorter, lower arcs. Seeds and positions are fixed at emission.
struct SiltVertex {
    float4 clip [[position]];
    float2 uv;
    float3 sun,world;
    half4 color [[flat]];
    float3 pattern;
};
vertex SiltVertex siltVertex(uint corner [[vertex_id]],uint instance [[instance_id]],
                             constant AquaFrame& f [[buffer(1)]],
                             constant AquaPlume *plumes [[buffer(3)]]) {
    uint group=instance/AquaMotesPerSite;
    constant AquaPlume& plume=plumes[group/4];
    uint site=group%4, mote=instance%AquaMotesPerSite;
    float load=plume.load[site];
    float2 seed=float2(site*AquaMotesPerSite+mote,plume.axis.z);
    float3 r=random3(seed), v=random3(seed+float2(263,31));
    float3 w=random3(seed+float2(519,213));
    bool grain=mote>=9;
    float burst=plume.axis.w;
    float age=plume.origin.w-.163*w.y;
    float life=grain ? .30+.56*r.y+.24*burst : 1.34+1.44*r.y+.35*burst;
    if(load<.012 || age<=0. || age>=life)
        return {float4(0.,0.,-1.,1.),0.,0.,0.,0.};
    float u=age/life;
    float strength=min(1.4,load);
    float size=plume.origin.z;
    float2 along=plume.axis.xy;
    float2 out=float2(-along.y,along.x)*(site%2==0 ? -1. : 1.);
    float travel=1.-exp(-age*(grain ? 5.8 : 2.95));
    float reach=(.043+.044*strength+.029*burst)*(.45+.8*v.x)*travel;
    // Neighbouring motes lift in small groups, breaking the outline
    // of the sheet before the fine fraction has time to disperse.
    float3 jet=random3(float2(site*12+mote/4,plume.axis.z+73.));
    reach*=.68+.68*jet.x;
    float across=(site<2 ? .064 : .055)+.032*(r.z-.5)+reach;
    float aft=(site<2 ? .052 : -.059)+.095*(r.x-.5)+.060*(jet.y-.5)-reach*(.56+.87*(v.y-.5));
    // Small curling motions decelerate as the plume spreads.
    float curl=6.28*(w.x+.65*u);
    aft+=.012*travel*sin(curl);
    across+=.008*travel*cos(curl);
    float2 xz=plume.origin.xy+size*(along*aft+out*across);
    float rise=(1.-exp(-age*(grain ? 11. : 4.8)))*(1.-u*u);
    float lift=(.016+.033*strength+.020*burst)*(.31+.96*v.z)*rise;
    float3 p=float3(xz.x,plume.floor[site]+size*(.002+lift*(grain ? .66 : 1.)),xz.y);
    float4 clip=submergedClip(p,f);
    float radius=grain ? .00072+.0011*w.z : (.012+.017*w.z)*(.85+1.09*travel+.46*u);
    float2 uv=float2(corner&1,corner>>1)*2.-1.;
    clip.xy+=uv*size*radius/(f.upTan.w*float2(f.rightAspect.w,1.));
    float fade=smoothstep(0.,grain ? .05 : .16,age)*(1.-smoothstep(.21,1.,u));
    float alpha=grain ? 1.12*sqrt(strength) : .564*strength/(1.+1.22*age);
    float3 color=grain ? mix(float3(.15,.105,.068),float3(1.,.89,.66),w.x)
                       : float3(.803,.643,.439)*(.89+.23*w.x);
    float3 surface=p+radius*size*(uv.x*f.rightAspect.xyz+uv.y*f.upTan.xyz);
    float2 drift=along*(-.032*travel)+out*(.054*travel);
    float3 pattern=grain ? float3(-1.) : float3((surface.xz-drift)*10.,2.+lift*5.+u*.36);
    float3 sun=shadowPosition(surface,f);
    sun.xy=sun.xy*float2(.5,-.5)+.5;
    return {clip,uv,sun,surface,half4(half3(color),half(saturate(alpha*fade))),pattern};
}
fragment half4 siltFragment(SiltVertex v [[stage_in]],depth2d<float> shadow [[texture(0)]],
                            constant AquaFrame& f [[buffer(1)]],constant AquaSwimmerShadow *swimmers [[buffer(2)]],
                            texture3d<half> field [[texture(20)]],texture2d<half> film [[texture(21)]]){
    half edge=half(saturate(1.-dot(v.uv,v.uv)));
    // Sample the same tileable volume as the morning clouds, in moving
    // water coordinates. This avoids hashing a noise field per fragment.
    if(v.pattern.z>=0.){
        half2 swirl=field.sample(volumeSampler,v.pattern).rg;
        edge*=clamp(1.02h+dot(swirl-.5h,half2(1.4h,1.85h)),.35h,1.58h);
    }
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float amount=1.-shadow.sample_compare(s,v.sun.xy,v.sun.z-.00022);
    swimmerLighting(v.world,f,swimmers,film,false,amount);
    half3 c=v.color.rgb*mix(half3(1.),half3(.68h,.74h,.81h),half(amount));
    return half4(c,saturate(v.color.a*edge*edge));
}

// Alpha stores height in metres. Put the sky at the cloud base so the
// MSAA resolve also carries fractional sky coverage on wires and leaves.
constant float skyHeight=1100.;
fragment float4 sky(Screen in [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                    texture2d<half> a [[texture(2)]],texture2d<half> b [[texture(3)]]) {
    return float4(skyLight(ray(in.uv,f),f,a,b),skyHeight);
}
float shade(float3 p,float3 n,bool rounded,depth2d<float> map,constant AquaFrame& f){
    float3 q=shadowPosition(p,f);
    float2 uv=q.xy*float2(.5,-.5)+.5;
    constexpr sampler s(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float texel=1./float(map.get_width());
    float bias=.00022;
    float incidence=dot(n,f.light.xyz);
    // The fade at the edge of the map is complete here. The local
    // self-shading of a rounded post still applies outside the map.
    if(max(abs(q.x),abs(q.y))>=.996)
        return rounded ? mix(.86,0.,smoothstep(-.04,.41,incidence)) : 0.;
    if(rounded){
        // In this sheared projection depth is height. Allow for the height
        // change across the filter on the sunlit side of a curved tube.
        float pitch=2.*f.lightRight.w*texel;
        float slope=length(n.xz)*f.light.y/max(.15,incidence);
        bias+=.091*min(.024,1.85*pitch*slope);
    }
    float receiver=q.z-bias;
    float sum=0.;
    for(int j=-1;j<=1;++j){
        for(int i=-1;i<=1;++i){
            float weight=float((2-abs(i))*(2-abs(j)));
            sum+=weight*map.sample_compare(s,uv+float2(i,j)*texel,receiver);
        }
    }
    float shadow=1.-sum/16.;
    // Filter coverage at two heights, rather than letting a single nearest
    // cable texel switch the entire filter from contact to distant shadow.
    float high=1.-.5*(map.sample_compare(s,uv,q.z-.091*2.5)
                     +map.sample_compare(s,uv,q.z-.091*4.5));
    if(shadow>0. && high>0.){
        float spread=.0035*6./f.lightRight.w;
        float penumbra=0.;
        for(int i=-3;i<=3;i++){
            float2 offset=float2(float(i)*.35,sin(2.4*float(i))*.52);
            penumbra+=map.sample_compare(s,uv+spread*offset,receiver);
        }
        shadow=mix(shadow,.74*(1.-penumbra/7.),high);
    }
    shadow*=1.-smoothstep(mix(.90,.58,high),.996,max(abs(q.x),abs(q.y)));
    // On the unlit side the pipe itself already blocks the sun. Use its
    // interpolated normal, even where the pipe is outside the sun map.
    return rounded ? mix(.86,shadow,smoothstep(-.04,.41,incidence)) : shadow;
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
float2 crackSpace(float2 xz) {
    float2 p=xz+float2(.083,.044)*(fbm(xz*5.)-.5)+.006*(noise(xz*83.)-.5);
    return float2(.77*p.x-.64*p.y,.64*p.x+.77*p.y)*.91;
}
float crackDistance(float2 p,bool baking) {
    float2 c=floor(p);
    float first=9.,second=9.;
    for(int j=-1;j<=1;++j)for(int i=-1;i<=1;++i){
        float2 cell=c+float2(i,j);
        float2 r=cell+.13+random3(cell).xy*.74-p;
        float d=dot(r,r);
        second=min(second,max(first,d));
        first=min(first,d);
    }
    // Crossing a cell boundary can change the nine sites. A site that
    // enters or leaves is at least 1.13 away at the boundary (see .13
    // inset above). Cap the second distance when computing a lower bound.
    if(baking)second=min(second,1.1*1.1);
    return (sqrt(second)-sqrt(first))*.55;
}

// Cache only a lower bound. A filtered unsigned distance would fill in
// narrow valleys and break hairlines when seen from a moving camera.
constant float2 crackOffset=float2(4.37,1.4);
constant float crackStep=.004;
constant float crackRange=.125;
kernel void bakeCracks(uint2 id [[thread_position_in_grid]],
                       texture2d<float,access::write> bounds [[texture(0)]]) {
    float2 size=float2(bounds.get_width(),bounds.get_height());
    float2 xz=(float2(id)+.5-.5*size)*crackStep+crackOffset;
    float2 p=crackSpace(xz);
    // Over half a texel per axis, smooth noise changes by <= 1.5 times
    // the L1 offset. Including both warps, p shifts by < .0114. The
    // distance gap scales this by at most 2*.55. Allow for R8 rounding.
    float d=crackDistance(p,true)-.013;
    bounds.write(float4(saturate(d/crackRange)),id);
}
float crack(float2 pos,float footprint,float hollow,texture2d<float> bounds) {
    // The widest possible crack is .0031 * (1 + .93 * .5) metres.
    float2 size=float2(bounds.get_width(),bounds.get_height());
    float2 cell=pos/crackStep+.5*size;
    if(all(cell>=0.) && all(cell<size) &&
       bounds.read(uint2(cell)).r*crackRange>footprint+.00455)return 0.;
    float2 xz=pos+crackOffset;
    float d=crackDistance(crackSpace(xz),false);
    if(d>footprint+.00455)return 0.;
    float w=(.0004+.0027*noise(xz*13.))*(1.+.93*hollow);
    return (1.-smoothstep(w*.25,w+footprint,d))*smoothstep(.29,.58,fbm(xz*1.7))*min(1.,w/footprint);
}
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

// Project each exposed face in its own plane so the fine pebbles do not
// stretch into streaks on the steep lip or the sides of loose fragments.
float3 projectionWeights(float3 n){
    float3 w=n*n;
    w*=w;
    return w/(w.x+w.y+w.z);
}
float3 stoneFace(float3 p,float3 n,texture2d<float> color){
    float3 w=projectionWeights(n);
    return color.sample(stoneSampler,p.zy).rgb*w.x+color.sample(stoneSampler,p.xz).rgb*w.y
          +color.sample(stoneSampler,p.xy).rgb*w.z;
}

// Match the three albedo projections on loose stone. Lift each pair of
// slopes into world space, then keep only the component along the surface.
float3 stoneNormal(float3 p,float3 n,texture2d<float> detail){
    float3 w=projectionWeights(n);
    float2 x=detail.sample(stoneSampler,p.zy).rg-.5;
    float2 y=detail.sample(stoneSampler,p.xz).rg-.5;
    float2 z=detail.sample(stoneSampler,p.xy).rg-.5;
    float3 g=w.x*float3(0.,x.y,x.x)+w.y*float3(y.x,0.,y.y)+w.z*float3(z,0.);
    return normalize(n-.84*(g-n*dot(g,n)));
}

float sandLight(float3 n,float3 light){
    return .64+.56*saturate(dot(n,light));
}
float3 fracture(float3 p,float3 n,float3 light,float2 cut,float fill,texture2d<float> asphalt,
                texture2d<float> silt,texture2d<float> siltDetail){
    float inset=max(cut.x,0.);
    float pockets=fbm(p.xz*12.)-.5;
    Grain sand=groundGrain(p.xz/.74,siltMean,silt,siltDetail);
    float scatter=.093*pockets+.054*(sand.color.a-.5);
    float apron=smoothstep(.028,.138,inset+scatter+.24*fill);
    float3 bed=mix(float3(.442,.341,.232),float3(.651,.532,.379),
                   smoothstep(.28,.72,fbm(p.xz*4.8)+.42*pockets));
    bed+=(sand.color.rgb-siltMean)*1.63;
    float occlusion=mix(1.,sand.detail.a,.72);
    float3 face=grainNormal(n,sand,.80*apron);
    // |scatter| <= .0735. Past 32 cm the apron and the depth fade
    // are saturated and even the last trace of exposed gravel is gone.
    if(simd_all(inset>=.32))return bed*occlusion*sandLight(face,light);
    float3 gravel=stoneFace(p/.84,n,asphalt)-roadMean;
    float3 aggregate=float3(.32,.306,.278)+gravel*.94+.19*pockets;
    // A dark binder course above lighter crushed stone. Measure from
    // the local paving, so the layer follows the buckled road surface.
    float depth=cut.y+.032*pockets+.049*gravel.r;
    aggregate*=.82+.30*smoothstep(.034,.070,depth);
    // Pale crushed fines are mixed with the sand near the loose edge.
    float fines=fill*(1.-smoothstep(.02,.32,inset));
    bed+=fines*(float3(.065,.101,.139)+.32*gravel);
    bed*=occlusion;
    float3 c=mix(aggregate,bed,apron)*sandLight(face,light);
    return c*(.82+.18*smoothstep(.035,.21,inset+scatter+.21*fill));
}
// street::shoreline stores distance to exposed ground in RG8 at 1 cm
// spacing. Differentiate across a few cells to soften chipped edges.
// A weak gradient means two competing banks: fade the ambiguous image.
struct Bank {
    float2 normal;  // points into the water
    float distance;
    float gain;
};
float2 waterline(texture2d<float> line,float2 p){
    constexpr sampler s(coord::pixel,filter::linear,address::clamp_to_edge);
    float2 center=.5*float2(line.get_width(),line.get_height());
    return line.sample(s,center+p*100.,level(0.)).rg*float2(.510,1.);
}
Bank bankAt(texture2d<float> line,float2 p){
    float2 shore=waterline(line,p);
    Bank bank={float2(0.),shore.x,0.};
    if(shore.y>0. && shore.x<.46){
        float2 dx=float2(.025,0.);
        float2 g=float2(waterline(line,p+dx).x-waterline(line,p-dx).x,
                        waterline(line,p+dx.yx).x-waterline(line,p-dx.yx).x);
        float len=length(g);
        bank.normal=g/max(len,.0001);
        bank.gain=.68*shore.y*smoothstep(.012,.025,len)*(1.-smoothstep(.026,.46,shore.x));
    }
    return bank;
}

struct WindSurface {
    float2 energy;   // swell, ripple
    float2 slope;
    float3 curvature; // xx, xz, zz for the light on the bed
};

// Each packet keeps its heading and spacing until it dies. Use a
// different projection of the same eddies to break up each long crest.
void wavePacket(thread WindSurface& water,Bank bank,float2 q,float elapsed,float3 eddies,
                AquaWindPacket packet,float amplitude,float spacing){
    if(amplitude<=0.)return;
    float2 dir=packet.direction;
    float k=packet.k,phase=packet.phase;
    float local=dot(eddies,float3(float2(packet.rotation),packet.angle));
    float a=amplitude*smoothstep(-.46,.37,local)*1.48;
    float crest=k*dot(q,dir)-1.12*sqrt(k)*elapsed+phase;
    water.slope+=dir*(a*sin(crest));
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
        water.curvature+=float3(back.x*back.x,back.x*back.y,back.y*back.y)*(b*curvatureK*cos(echo));
    }
}

// A gust sweeps across the street roughly with the clouds. The water
// and both verges query the same arrival time, direction and streaks.
constant float gustInterval=7.2;
float windClock(float2 p,float t){return t+3.-dot(p,float2(.41,-.13));}
struct Gust {
    float age,duration,delay,power;
    float2 direction,patch;
};
float2 gustShear(float id){return (random3(float2(id,71.)).xy-.5)*.13;}
float2 gustDirection(float2 shear){return normalize(float2(.41,-.13)+shear);}
bool gustAt(float2 p,float clock,float id,thread Gust& g){
    float3 seed=random3(float2(id,79.));
    float2 shear=gustShear(id);
    float delay=gustInterval*id+1.6+4.8*seed.x;
    float age=clock-delay-dot(p,shear);
    if(age<-.5 || age>6.)return false;
    float2 patch=p*float2(.56,.86)+float2(7.4,-3.1)*id;
    // Bow the front around sheltered patches.
    age+=.86*(noise(patch)-.5);
    g={age,1.25+2.15*seed.z,delay,seed.y,gustDirection(shear),patch};
    return true;
}
float gustStrength(Gust g){
    float streak=noise(g.patch*2.1-float2(.63,-.25)*g.age);
    return (.68+.64*g.power)*(.45+.87*streak);
}

// A street-fixed 25 cm grid amortizes the wind over the leaves and all
// three vertex passes. Closed-form responses keep seeking and pausing
// independent of display rate. No feedback from footsteps or wakes.
kernel void plantWind(uint2 id [[thread_position_in_grid]],constant AquaFrame& f [[buffer(0)]],
                      texture2d<half,access::write> field [[texture(0)]]){
    float2 uv=(float2(id)+.5)/float2(field.get_width(),field.get_height())-.5;
    float2 p=uv*windSpan;
    float t=f.eyeTime.w;
    float clock=windClock(p,t);
    float slot=floor(clock/gustInterval);
    float phase=dot(p,float2(1.7,2.6));
    float2 quiet=.044*float2(sin(2.4*t-phase),.53*sin(3.1*t+phase));
    float2 grass=quiet,twig=.82*quiet;
    // The sheared front can arrive a slot early at the outer verges.
    for(int i=-2;i<=1;i++){
        Gust g;
        if(!gustAt(p,clock,slot+float(i),g))continue;
        float a=g.age,d=g.duration;
        if(a<=0. || a>=d+1.65)continue;
        float force=gustStrength(g);
        float2 crosswind=float2(-g.direction.y,g.direction.x);
        float gustPhase=phase+g.delay;
        float fast=smoothstep(0.,.31,a)*(1.-smoothstep(.53*d,d+.37,a));
        float slow=smoothstep(.09,.86,a)*(1.-smoothstep(.70*d,d+.96,a));
        float flick=sin(8.7*a+gustPhase);
        grass+=fast*force*(g.direction*(.74+.19*flick)+crosswind*(.17*sin(5.4*a-gustPhase)));
        // Woody stems integrate the small streaks and spring back once
        // as the gust dies. The last oscillation fades into the lull.
        float tail=smoothstep(d+.23,d+.93,a)*(1.-smoothstep(d+.93,d+1.65,a));
        float load=.47*force+.42*(.68+.64*g.power);
        twig+=load*(g.direction*(slow*(.86+.15*sin(4.6*a+gustPhase))-.18*tail)
                   +crosswind*(.14*slow*sin(3.7*a-gustPhase)));
    }
    // Ease the last few metres to stillness at the distant treeline.
    float edge=1.-smoothstep(.36,.49,max(abs(uv.x),abs(uv.y)));
    field.write(half4(edge*float4(grass/max(1.,length(grass)),twig/max(1.,length(twig)))),id);
}

// Across the flooded strip the clock differs from the origin by less
// than one interval. Keep slots -3 through +2 for both the current gust
// and its predecessor, including the wind grid beyond the waterline.
float firstGust(float t){
    return floor(windClock(float2(0.),t)/gustInterval)-float(AquaGustSlots/2);
}

// Only the envelope, distortion and reflection vary across a wave packet.
// Share its random heading, frequency and phase across all three paths.
static_assert(AquaPacketsPerGust==2+2*4,"Two leading trains and two generations of four");
kernel void prepareWind(uint lane [[thread_position_in_grid]],constant AquaFrame& f [[buffer(0)]],
                        device AquaWindPacket* packets [[buffer(1)]]){
    float id=firstGust(f.eyeTime.w)+float(lane/AquaPacketsPerGust);
    int j=int(lane%AquaPacketsPerGust);
    // Two leading trains, then two generations of four trailing trains.
    bool front=j<2;
    int train=front?j:(j-2)%4;
    bool fine=train>=2;
    float2 downwind=gustDirection(gustShear(id));
    float3 r=random3(float2(id,120+j));
    float angle=(train%2==0?1.:-1.)*(front?mix(.38,.94,r.x):mix(.08,fine?1.03:.72,r.x));
    float k=front?mix(69.,112.,r.y):fine?mix(76.,143.,r.y):mix(32.,59.,r.y);
    float phase=r.z*2.*M_PI_F;
    float2 dir=downwind*cos(angle)+float2(-downwind.y,downwind.x)*sin(angle);
    float change=.42+.19*random3(float2(id,141+train)).x;
    packets[lane]={dir,k,phase,float2(cos(phase),sin(phase)),angle,change};
}

// Sample the current and preceding time slots so tails can cross a boundary.
// Within the flooded strip the front delay remains positive and even the
// longest tail ends before the second boundary. No per-frame random state.
WindSurface windWaves(float2 p,float t,texture2d<float> line,
                      constant AquaWindPacket* table,float spacing){
    float clock=windClock(p,t);
    float slot=floor(clock/gustInterval);
    WindSurface water={float2(0.),float2(0.),float3(0.)};
    for(int i=0;i<2;i++){
        float id=slot-float(i);
        Gust g;
        if(!gustAt(p,clock,id,g))continue;
        float age=g.age,duration=g.duration;
        float ripple=smoothstep(0.,.48,age)*(1.-smoothstep(.56*duration,duration+.75,age));
        float swell=smoothstep(.06,.94,age)*(1.-smoothstep(.73*duration,duration+2.,age));
        if(ripple+swell==0.)continue;
        Bank bank=bankAt(line,p);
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
        constant AquaWindPacket* packets=table+index*AquaPacketsPerGust;
        #pragma unroll
        for(int j=0;j<2;j++){
            wavePacket(water,bank,q,elapsed,eddies,packets[j],.007*strength*ripple*front,spacing);
        }
        #pragma unroll
        for(int j=0;j<4;j++){
            bool fine=j>=2;
            float rise=fine?ripple*(1.-front):swell*(1.-.55*front);
            float life=age/(duration+(fine?.75:2.));
            float change=packets[2+j].change;
            float blend=smoothstep(change-.21,change+.21,life);
            #pragma unroll
            for(int generation=0;generation<2;generation++){
                float fade=generation==0?1.-blend:blend;
                float a=strength*rise*(fine?.006:.010)*fade;
                wavePacket(water,bank,q,elapsed,eddies,packets[2+j+4*generation],a,spacing);
            }
        }
    }
    return water;
}

// Cache only the wind shared by the surface and the caustics. Keep the
// lattice fixed to the street as the camera moves. One texel spans 1.5 to
// 6 mm depending on focus distance (shortest wavelength is about 44 mm).
float gridStep(constant AquaFrame& f){
    return clamp(f.forward.w*.002,.0015,.006);
}
float2 gridCenter(constant AquaFrame& f){
    float step=gridStep(f);
    float2 center=f.eyeTime.xz+f.forward.xz*min(3.,f.eyeTime.y/max(.01,-f.forward.y));
    return round(center/step)*step;
}
// A column can feed the surface at y=0 or caustics on submerged
// geometry. Refraction lifts the bottom, so the full physical depth
// is conservative. Include the cubic footprint and raster coverage.
bool waveVisible(float2 p,constant AquaFrame& f){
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
kernel void waveField(uint2 id [[thread_position_in_grid]],constant AquaFrame& f [[buffer(0)]],
                      constant AquaWindPacket* packets [[buffer(1)]],
                      texture2d<half,access::write> slope [[texture(0)]],
                      texture2d<half,access::write> curvature [[texture(1)]],
                      texture2d<float> line [[texture(2)]]){
    float spacing=gridStep(f);
    float2 p=gridCenter(f)+(float2(id)-.5*float(slope.get_width()))*spacing;
    if(!waveVisible(p,f))return;
    WindSurface w=windWaves(p,f.eyeTime.w,line,packets,spacing);
    slope.write(half4(float4(w.slope,w.energy)),id);
    curvature.write(half4(float4(w.curvature,causticGain(p,f.eyeTime.w,w.energy))),id);
}
// Catmull-Rom interpolation. Combine the two middle weights of each
// axis into a hardware linear sample and omit the tiny corner terms.
float4 interpolateWind(float2 texel,texture2d<half> field){
    constexpr sampler s(coord::pixel,filter::linear,address::clamp_to_edge);
    float2 cell=floor(texel)+.5;
    float2 a=fract(texel),b=1.-a;
    float2 low=-.5*a*b*b,high=-.5*a*a*b;
    float2 mid=1.-low-high;
    float2 uv=cell+a*(.5+a*(2.-1.5*a))/mid;
    float4 c=float4(field.sample(s,uv));
    float4 u=float4(field.sample(s,float2(cell.x-1.,uv.y)))-c;
    float4 v=float4(field.sample(s,float2(cell.x+2.,uv.y)))-c;
    float4 x=float4(field.sample(s,float2(uv.x,cell.y-1.)))-c;
    float4 y=float4(field.sample(s,float2(uv.x,cell.y+2.)))-c;
    return c+mid.y*(low.x*u+high.x*v)+mid.x*(low.y*x+high.y*y);
}
// The surface reads xy (slope) and w (ripples). The bed reads xyz
// (curvature) and w (modulated light intensity). Keep cubic sampling
// for reflections, where subpixel wires reveal even small slope errors.
float4 windSample(float2 p,constant AquaFrame& f,texture2d<half> field,texture2d<float> line,
                  constant AquaWindPacket* packets,bool bed){
    float2 offset=(p-gridCenter(f))/gridStep(f);
    float radius=.5*float(field.get_width());
    float inside=radius-max(abs(offset.x),abs(offset.y));
    // Blend back to the analytic solution around the edge of the cache
    // and as the view tilts toward the horizon.
    float blend=smoothstep(2.,10.,inside)*f.focus.w;
    float4 cached=0.;
    if(blend>0.){
        constexpr sampler tap(coord::pixel,filter::linear,address::clamp_to_edge);
        cached=bed?float4(field.sample(tap,offset+radius+.5)):interpolateWind(offset+radius,field);
    }
    if(blend>=1.)return cached;
    WindSurface w=windWaves(p,f.eyeTime.w,line,packets,0.);
    float4 exact=bed?float4(w.curvature,causticGain(p,f.eyeTime.w,w.energy)):float4(w.slope,w.energy);
    return mix(exact,cached,blend);
}
float caustic(float3 p,constant AquaFrame& f,float pixel,texture2d<half> field,texture2d<float> line,
               constant AquaWindPacket* packets){
    const float onset=.004;
    if(p.y>=-onset || pixel>=.009)return 0.;
    float4 wind=windSample(p.xz,f,field,line,packets,true);
    float strength=wind.w*(1.-smoothstep(.002,.009,pixel));
    if(strength<=0.)return 0.;
    float3 h=wind.xyz*1.42;
    float area=abs((1.+h.x)*(1.+h.z)-h.y*h.y);
    float fold=1.-smoothstep(0.,.24+pixel*16.,area);
    return (fold*fold*.176-.019)*strength*smoothstep(onset,.064,-p.y);
}
// Feather the outer 6% into the opposite border before differentiating.
// The generated image is diffuse colour, not a measured displacement scan.
float3 reliefTile(texture2d<float> src,float2 uv,float lod){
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
float surfaceLuma(float3 c){ return dot(c,float3(.23,.68,.09)); }

kernel void bakeRelief(texture2d<float> src [[texture(0)]],
                         constant uint& bark [[buffer(0)]],
                         texture2d<float,access::write> color [[texture(1)]],
                         texture2d<float,access::write> detail [[texture(2)]],
                         uint2 id [[thread_position_in_grid]]){
    uint2 size=uint2(color.get_width(),color.get_height());
    if(any(id>=size))return;
    float2 texel=1./float2(size), uv=(float2(id)+.5)*texel;
    float3 base=reliefTile(src,uv,0.);
    float l=surfaceLuma(base), local=surfaceLuma(reliefTile(src,uv,3.));
    float relief=l-local;
    float pore=smoothstep(.035,.22,-relief);
    float2 slope;
    for(int i=0;i<2;i++){
        float2 d=i==0?float2(texel.x,0):float2(0,texel.y);
        float fine=surfaceLuma(reliefTile(src,uv+d,0.)-reliefTile(src,uv-d,0.));
        float broad=surfaceLuma(reliefTile(src,uv+d*3.,1.5)-reliefTile(src,uv-d*3.,1.5));
        slope[i]=fine*1.35+broad*1.7;
        if(bark){
            // Flaky edges and the wider shoulders of the furrows. Keep
            // the broad slope in the map as the fine detail mips out.
            float ridge=surfaceLuma(reliefTile(src,uv+d*9.,2.8)-reliefTile(src,uv-d*9.,2.8));
            slope[i]=fine*.72+broad*1.38+ridge*1.58;
        }
    }
    float rough=clamp(.77-.86*relief+.14*pore,.48,.99);
    color.write(float4(base,.5+relief*2.),id);
    detail.write(float4(.5+slope*.5,rough,1.-.48*pore),id);
}

// Two side projections in the plane of growth. Both use metres, with
// the same longitudinal coordinate, even across a taper or a leaning fork.
float3 barkSurface(Surface v,float3 n,float3 light,float3 view,
                   texture2d<float> color,texture2d<float> detail){
    float radius=length(v.local);
    float3 axis=v.local/max(.0001,radius);
    float3 side=normalize(cross(axis,abs(axis.y)>.85?float3(1,0,0):float3(0,1,0)));
    float3 across=cross(axis,side);
    float3 p=v.world;
    float3 q=float3(dot(p,side),dot(p,across),-dot(p,axis))/.55;
    // Break up long repeats without changing the proportions of the plates.
    float drift=noise(q.xz*1.7+q.y*.42)-.5;
    q.xy+=.056*drift;
    q.z+=.14*(noise(q.xy*1.51+q.z*.54)-.5);
    float2 a=q.xz,b=q.yz+float2(.43,.67);
    float2 w=abs(float2(dot(n,across),dot(n,side)));
    w*=w;
    w*=w;
    float t=w.y/max(.001,w.x+w.y);
    float4 ca=color.sample(stoneSampler,a),cb=color.sample(stoneSampler,b);
    float4 da=detail.sample(stoneSampler,a),db=detail.sample(stoneSampler,b);
    float4 grain=mix(ca,cb,t), relief=mix(da,db,t);
    float mature=smoothstep(.014,.096,radius);
    float3 slope=mix(side*(da.r*2.-1.),across*(db.r*2.-1.),t)-axis*(relief.g*2.-1.);
    slope-=n*dot(n,slope);
    float3 face=normalize(n-slope*(.25+.96*mature));
    float3 base=v.tint+(grain.rgb-float3(.471,.424,.376))*(.32+.64*mature);
    float patch=fbm(p.xz*5.+p.y*2.34);
    // Grey-green colonies on the upper side of limbs. Let flakes of
    // bark interrupt the patches and leave the deepest fissures open.
    float spot=patch+.18*(noise(p.xz*38.+p.y*29.)-.5)+.11*n.y;
    float lichen=smoothstep(.51,.74,spot+.14*(grain.a-.5))*smoothstep(.12,.41,grain.g);
    base=mix(max(.065,base),float3(.54,.57,.425)+.48*(grain.rgb-.4),.66*lichen);
    float occlusion=mix(1.,relief.a,.7*mature);
    float sky=.721+.22*face.y-.082*face.z+.045*face.x;
    float sun=saturate(dot(face,light));
    float scatter=pow(saturate(dot(face,normalize(light+view))),9.);
    float sheen=.09*(1.-relief.b)*scatter*sun;
    return (base*(sky+.46*sun)+sheen)*occlusion;
}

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

// The cutouts write depth like the rest of the street. Coverage lives in
// the sample mask, leaving alpha available for the signed water depth.
constexpr sampler leafSampler(address::clamp_to_edge,filter::linear,mip_filter::linear,
                              lod_clamp(0.,5.));
struct LeafDepth { float4 clip [[position]]; float2 uv; };
vertex LeafDepth leafSunVertex(uint id [[vertex_id]],texture2d<half> wind [[texture(0)]],device const AquaVertex* mesh [[buffer(0)]],
                            constant AquaFrame& f [[buffer(1)]],constant AquaPose *poses [[buffer(2)]]) {
    Surface v=streetPose(mesh[id],poses,f,wind);
    return {float4(shadowPosition(v.world,f),1.),v.uv};
}
fragment void leafShadow(LeafDepth v [[stage_in]],texture2d<float> atlas [[texture(1)]]) {
    if(atlas.sample(leafSampler,v.uv).a<.51)discard_fragment();
}
// Preserve the mist that hides the ends of the pavement, but keep the
// treetops and the cables in front of the white blocks in the same air.
float morningHaze(float3 p,constant AquaFrame& f){
    float d=distance(p,f.eyeTime.xyz);
    float mist=.32*smoothstep(8.,74.,d);
    float air=.42*smoothstep(8.,132.,d);
    float street=mix(mist,air,smoothstep(.0,4.5,p.y));
    return mix(street,.74,smoothstep(115.,335.,d));
}
float3 foliage(Surface v,float4 leaf,constant AquaFrame& f,depth2d<float> shadow){
    float3 p=v.world;
    float direct=saturate(dot(normalize(v.normal),f.light.xyz));
    float occlusion=shade(p,float3(0,1,0),false,shadow,f);
    float rise=1.-fract(v.uv.y*2.);
    float3 c=leaf.rgb*v.tint;
    c=mix(c,float3(surfaceLuma(c)),.21);
    c*=float3(.93,.92,1.03)*(.62+.22*direct+.27*rise);
    c+=float3(.045,.059,.083);
    c*=mix(float3(1.),float3(.53,.61,.74),occlusion*.83);
    return mix(c,float3(.81,.88,.955),morningHaze(p,f));
}
struct LeafSamples { float4 color [[color(0)]]; uint mask [[sample_mask]]; };
fragment LeafSamples leafWorld(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                   depth2d<float> shadow [[texture(0)]],texture2d<float> atlas [[texture(1)]]){
    float4 leaf=atlas.sample(leafSampler,v.uv);
    if(leaf.a<.32)discard_fragment();
    return {float4(foliage(v,leaf,f,shadow),v.world.y),leaf.a<.67?0x5u:0xfu};
}
fragment float4 leafMirror(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                   depth2d<float> shadow [[texture(0)]],texture2d<float> atlas [[texture(1)]]){
    float4 leaf=atlas.sample(leafSampler,v.uv);
    if(leaf.a<.49)discard_fragment();
    return float4(foliage(v,leaf,f,shadow),1.);
}

float3 forestFloor(float3 p,float3 n,float3 light,float2 st,float slope,
                   texture2d<float> humus,texture2d<float> soilDetail){
    Grain earth=groundGrain(st/1.05,float3(.39,.32,.255),humus,soilDetail);
    float3 face=grainNormal(n,earth,.52);
    float wet=1.-smoothstep(.0,.083,p.y+.026*(earth.color.a-.5));
    float moss=smoothstep(.48,.78,fbm(st*1.66)+.18*(earth.color.a-.5));
    float3 c=earth.color.rgb*mix(float3(1.),float3(.74,.98,.55),moss);
    c*=earth.detail.a*(.74+.33*saturate(dot(face,light))-.12*slope);
    c*=mix(float3(1.),float3(.64,.65,.66),wet);
    return c;
}

// A thin mat on long-submerged concrete. Measure from the still water
// plane, before refraction, so waves and the camera cannot move the growth.
float3 kerbMoss(float3 c,float3 p,float3 n,float joint,float pore,texture2d<float> humus){
    float2 st=p.zy+p.x*float2(.63,.82);
    float footprint=length(fwidth(st));
    float colonies=mix(fbm(11.*st),.5,smoothstep(.012,.055,footprint));
    float3 grain=stoneFace(p/.31,n,humus)-float3(.39,.32,.255);
    float detail=dot(grain,float3(.3,.6,.1));
    float flecks=noise(st*235.)-.5;
    float fine=1.-smoothstep(.001,.004,footprint);
    float patch=colonies+.64*detail+.18*fine*flecks+.14*joint-.5*pore;
    float submerged=1.-smoothstep(-.032,.0,p.y+.022*(.5-saturate(patch)));
    float cover=submerged*smoothstep(.37,.65,patch);
    float tips=saturate(.35+2.8*detail+.6*fine*flecks+.34*(colonies-.5));
    float3 moss=mix(float3(.40,.56,.23),float3(.85,1.01,.42),tips);
    return mix(c,c*moss,.78*cover);
}

// Soft chalking and faint runoff under the painted edges. Use metres on
// the wall so stains stay in place in both the direct and reflected view.
float agedPaint(float3 p,float3 n,float2 uv){
    float side=dot(p.xz,float2(n.z,-n.x));
    float patch=noise(float2(side*.56,p.y*.71));
    float run=noise(float2(side*5.8,p.y*.44));
    float face=1.-abs(n.y);
    float edge=1.-saturate(uv.y);
    float streak=face*smoothstep(.36,.93,run)*exp(-edge*4.);
    return (.945+.088*patch-.085*streak)*(1.-.27*saturate(-n.y));
}

// Broad leaves seen from below. Fade the vein relief as it falls below
// pixel size, including in the lower resolution water reflection.
float3 crownLeaf(Surface v,float3 n,float3 view,float3 light,float shadeAmount){
    float2 uv=v.uv;
    float x=abs(uv.x);
    float footprint=max(.001,length(fwidth(uv)));
    float scale=1.-smoothstep(.015,.105,footprint);
    float rib=1.-smoothstep(.002,.008+.45*footprint,x);
    float vein=uv.y-.51*x-.55*x*x+.015*sin(uv.y*14.+uv.x*4.);
    float veinDist=abs(fract(vein*6.+.5)-.5);
    float ribs=1.-smoothstep(.004,.033+footprint*2.,veinDist);
    float2 st=uv+v.tint.rg*25.;
    float mottling=noise(st*9.)-.5;
    float speckle=noise(st*45.)-.5;
    float relief=.044*cos(vein*37.7)+.081*speckle;
    float3 base=v.tint*(.82+.21*uv.y+.22*mottling+scale*relief);
    base+=scale*(rib*.081+ribs*.044)*float3(1.,.84,.36);
    float sun=abs(dot(n,light));
    float back=saturate(-dot(view,light));
    float3 diffuse=base*(.58+.29*sun+.09*n.y)+float3(.058,.068,.097);
    float3 through=base*float3(.45,.36,.12)*(.22+.78*sun)*(.48+.52*back);
    float sheen=pow(abs(dot(n,normalize(view+light))),24.);
    return diffuse*mix(float3(1.),float3(.61,.69,.83),shadeAmount)
        +(through+.067*sheen)*(1.-shadeAmount);
}

// Sample all three planes at the same physical scale. Offset the bands
// independently so patterns do not line up at the shoulder.
float3 pigmentLayer(texture2d<float> tile,float3 p,float3 w,float row){
    constexpr sampler skin(address::mirrored_repeat,filter::linear,mip_filter::linear,max_anisotropy(4));
    float3 color=w.x*tile.sample(skin,p.zy+float2(.31,.23+row)).rgb
                +w.y*tile.sample(skin,p.xz+float2(.51,.50+row)).rgb
                +w.z*tile.sample(skin,p.xy+float2(.51,.67-row)).rgb;
    return color-float3(.600,.443,.255);
}

// Both the projection and its weights live in the undeformed animal's
// frame. A turn must not move the pigment under the specular highlights.
float3 shellPigment(Surface v,texture2d<float> tile){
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
    return mix(float3(value),variation,.37)*1.16;
}

// Trace into the undeformed segment. Its lateral axis stays horizontal
// in both the pond and the inspection camera, even on a diving turn.
float3 tissueRay(Surface v,float3 view){
    float3 axis=normalize(float3(v.trunkAxis));
    float3 side=normalize(cross(axis,float3(0,1,0)));
    float3 sight=view*float3x3(axis,cross(side,axis),side);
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
constant float4 gutGlands[6]={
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
float3 cuticle(Surface v,float3 rayIn,texture2d<float> tile,float incidence,float spec,float facing){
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
float3 swimmingLobe(Surface v,float3 pigment,float diffuse,float spec,thread float& alpha){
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
float3 transmittedLight(float thickness,float incidence,float forward,thread float& shade){
    float3 pass=exp2(-float3(.21,.29,.39)*thickness);
    float back=saturate(.32-.68*incidence);
    float scatter=back*(.13+.46*forward*forward);
    shade*=1.-pass.g*(.22+.62*back);
    return pass*scatter;
}

// Shared by the street and the specimen viewer, before atmospheric effects.
float3 radiodontColor(Surface v,float3 n,float3 view,float3 light,texture2d<float> pigmentMap,
        bool submerged,thread float& alpha,thread float& shadeAmount){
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
        c+=transmittedLight(chord,incidence,forward,shadeAmount);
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
        c+=transmittedLight(path,incidence,forward,shadeAmount);
    }
    return c;
}

// Integral of one bar per period, covering a quarter of the interval.
float railIntegral(float x){
    return .25*floor(x)+clamp(fract(x)-.375,0.,.25);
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

float3 trilobiteColor(Surface v,float3 n,float3 view,float3 light,texture2d<float> tile){
    float3 mm=v.local*1000.;
    float pixel=max(length(dfdx(mm)),length(dfdy(mm)));
    float3 w=float3(v.restNormalId.xyz);
    w*=w; w*=w; w/=max(.00001,w.x+w.y+w.z);
    float id=float(v.restNormalId.w)-float(AquaSwimWakes);
    float3 texture=pigmentLayer(tile,mm/77.,w,.193*id);
    float3 halfDir=normalize(view+light);
    float facing=saturate(abs(dot(view,n)));
    if(v.kind==ShoreEye){
        // The small crescent visual surface faces outwards under its brow.
        float4 lens=eyeFacet(v.uv*float2(49.,11.));
        float detail=1.-smoothstep(.038,.17,pixel);
        float glint=saturate(dot(n,halfDir)+detail*.38*lens.z);
        float3 iris=v.tint*(.75+.54*saturate(dot(n,light))+detail*(.48*lens.x+.46*lens.y));
        return iris+.28*pow(glint,54.)+.082*pow(1.-facing,3.)+.055*texture;
    }
    float3 c=v.tint;
    if(v.kind==ShoreTrilobiteLimb){
        float membrane=step(32.,v.uv.x)*(1.-step(64.,v.uv.x));
        c+=.38*texture;
        c*=.54+.40*saturate(dot(n,light))+.18*(1.-facing);
        c+=float3(.16,.113,.060)*(.36+.64*membrane)*saturate(-dot(n,light));
        return c+.104*pow(saturate(dot(n,halfDir)),31.);
    }
    // Only the shields and free plates carry the mineralised surface.
    // See plate_u in olenoides.rs. Keep the ventral lining, coxae and
    // mouth subdued even when they are visible between flexing plates.
    if(v.uv.x<1.5){
        float sun=saturate(dot(n,light));
        return (c+.29*texture)*(.57+.46*sun)+.060*pow(saturate(dot(n,halfDir)),18.);
    }

    // Pigment below the surface. Vary the hue more than the brightness
    // and keep the large markings independent of the reflective layer.
    float3 p=(2.*(mm.x+mm.y+mm.z)/3.-mm)+float3(7.,5.,3.)*id;
    float3 q=p*.164;
    float clouds=.65*shellNoise(q)+.35*shellNoise(q.yzx*2.13+7.1)-.5;
    float3 fine=pigmentLayer(tile,mm.zxy/23.8,w.zxy,.53-.103*id);
    float gray=dot(texture+.38*fine,float3(.24,.63,.13));
    float slide=saturate(-v.uv.y);
    float inset=max(0.,v.uv.x-2.);
    float rim=1.-smoothstep(.04,2.35,inset);
    float edge=smoothstep(16.,23.,abs(mm.z));
    float shoulder=abs(mm.z)+1.75*clouds;
    float mantle=smoothstep(6.,9.,shoulder)*(1.-smoothstep(10.,13.,shoulder));
    float trace=smoothstep(12.1,13.1,shoulder)*(1.-smoothstep(13.1,14.6,shoulder));
    float dorsal=smoothstep(5.,9.,mm.y);
    float freckles=smoothstep(.68,.91,shellNoise(1.8*p+clouds))*(1.-smoothstep(.14,.55,pixel));
    c+=float3(.30,.27,.20)*gray+.063*texture+float3(.096,.080,.051)*clouds;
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
    return max(float3(.024),c)*(.580+.53*sun)
        +float3(.923,.978,1.)*coat+float3(.074,.087,.093)*grazing;
}

// 37 carries the axial distance and either signed cross-section height
// (-1..1) or a tract identifier. Only the internal tracts write depth.
float3 pikaiaColor(Surface v,float3 n,float3 view,float3 light,thread float& alpha){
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
        float filter=1.-smoothstep(.17,.67,fwidth(phase));
        float band=fract(phase)-.5;
        float muscle=smoothstep(.034,.094,u)*(1.-.74*film)*filter;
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

// Only the road material is time independent at a fixed viewpoint.
// The animated shadow, focused light, water and lens still run every frame.
float3 roadMaterial(Surface v,float3 n,float3 view,float3 light,float pixel,
                    texture2d<float> cracks,
                    texture2d<float> asphalt,texture2d<float> asphaltDetail,
                    texture2d<float> silt,texture2d<float> siltDetail,
                    texture2d<float> humus,texture2d<float> soilDetail){
    float3 p=v.world;
    // Worn differs from inset by at most .0165 m. Beyond that, a
    // 12 mm drop completely replaces the asphalt. Skip its fractured
    // paint, grain and highlights only for whole groups, so neighbouring
    // pixels still agree on derivatives at the transition.
    if(simd_all(v.uv.x>.017 && v.uv.y>.012 && p.x<3.48))
        return fracture(p,n,light,v.uv,v.local.y,asphalt,silt,siltDetail);
    Grain road=groundGrain(p.xz/.49,roadMean,asphalt,asphaltDetail);
    float3 c=pavement(p,v.local.x,n,view,light,pixel,road,v.uv.x,v.local.z,cracks)*v.tint;
    float fill=v.local.y;
    if(v.uv.x>-.075 || fill>0.){
        float worn=v.uv.x+.022*(road.color.a-.5)+.011*(noise(p.xz*101.)-.5);
        float edge=1.-smoothstep(0.,.057,abs(worn+.014));
        c*=1.-.19*edge*(1.-fill);
        float broken=smoothstep(.002,.012,v.uv.y+.38*min(0.,worn));
        // Opaque silt in the slip gives way to thin streaks over the
        // paint and road grain on the outside of the washout.
        float flecks=.56*(road.color.a-.5)+.37*(noise(p.xz*26.)-.5);
        float deposit=saturate(fill*(.64+flecks));
        float sand=max(deposit,smoothstep(-.072,.035,worn)*fill);
        float3 base=fracture(p,n,light,v.uv,fill,asphalt,silt,siltDetail);
        c=mix(c,base,max(broken,sand));
    }
    // Run the same soil over the road edge, with fingers of dark,
    // wet silt between the stones. The two meshes share the seam UV.
    if(p.x>3.48 && abs(p.z+5.5)<2.36){
        float2 st=float2(p.x-4.4+.45*p.y,p.z);
        float fingers=.38*fbm(p.xz*4.)+.14*(noise(p.xz*38.)-.5);
        float reach=1.-smoothstep(1.53,2.33,abs(p.z+5.5)+.19*(noise(p.xz*5.)-.5));
        float edge=smoothstep(-.24,.02,st.x+reach*(.16+fingers));
        c=mix(c,forestFloor(p,n,light,st,0.,humus,soilDetail),edge*reach);
    }
    return c;
}

fragment float4 bakeRoad(Surface v [[stage_in]],uint face [[primitive_id]],constant AquaFrame& f [[buffer(1)]],
                         texture2d<float> cracks [[texture(24)]],
                         texture2d<float> asphalt [[texture(8)]],texture2d<float> asphaltDetail [[texture(9)]],
                         texture2d<float> silt [[texture(10)]],texture2d<float> siltDetail [[texture(11)]],
                         texture2d<float> humus [[texture(12)]],texture2d<float> soilDetail [[texture(13)]]){
    float3 view=normalize(f.eyeTime.xyz-v.world);
    float pixel=max(.00006,length(fwidth(v.world.xz))*.64);
    return float4(roadMaterial(v,normalize(v.normal),view,f.light.xyz,pixel,cracks,
                               asphalt,asphaltDetail,silt,siltDetail,humus,soilDetail),float(face&2047u));
}

// One fixed patch per animal. The relief is independent of the camera,
// so it can be reused across frames even as the refracted image moves.
struct PrintVertex {
    float4 clip [[position]];
    float2 claw;
    float load;
};
constant float printScale=2000.; // two texels per mm
float2 printCentre(uint i){
    return (float2(i%AquaTrackColumns,i/AquaTrackColumns)+.5)*float(AquaTrackTile);
}
vertex PrintVertex printVertex(uint vid [[vertex_id]],uint id [[instance_id]],
                               device const AquaImprint *marks [[buffer(0)]],
                               constant float& now [[buffer(1)]]){
    AquaImprint m=marks[id];
    float2 u=float2(vid&1u,vid>>1u)*2.-1.;
    float2 axis=m.cut.xy;
    // Older cuts slump at the edges as they fill. Leave a gutter
    // even on a turn near the boundary of a crawler's patch.
    float age=saturate((now-m.site.w)/float(AquaTrackSeconds));
    float2 extent=float2(m.cut.z,.49+.23*m.cut.z)*(1.+float2(.08,.34)*age);
    if(any(abs(m.site.xy)*printScale>float(AquaTrackTile)*.5-10.))
        return {float4(-2.,-2.,0.,1.),float2(0.),0.};
    float2 local=1.95*u*extent;
    float2 offset=axis*local.x+float2(-axis.y,axis.x)*local.y;
    float2 pos=printCentre(uint(m.site.z))+m.site.xy*printScale+2.*offset;
    float2 size=float2(AquaTrackColumns,AquaCrawlers/AquaTrackColumns)*float(AquaTrackTile);
    float2 clip=pos/size*float2(2.,-2.)+float2(-1.,1.);
    float load=m.cut.w*(1.-smoothstep(.12,1.,age));
    return {float4(clip,0.,1.),1.95*u,load};
}
fragment half printRelief(PrintVertex v [[stage_in]]){
    // The three tiny claws merge into one tapered hollow in wet silt.
    // Leave a low crescent of displaced sediment at the end of the push.
    float2 p=v.claw;
    p.y*=1.-.22*p.x;
    float r=dot(p,p);
    float pit=exp(-2.15*r);
    float rim=exp(-4.6*(r-1.05)*(r-1.05))*(.095+.15*saturate(p.x));
    return half((rim-pit)*v.load);
}

float3 trackedSand(float3 c,Surface v,float pixel,float3 light,
                   constant float4 *patches,texture2d<half> tracks){
    if(v.uv.x<.055 || pixel>.00175)return c;
    constexpr sampler tap(coord::pixel,filter::linear,address::clamp_to_edge);
    for(uint i=0;i<AquaCrawlers;i++){
        float2 d=(v.world.xz-patches[i].xy)*printScale;
        if(any(abs(d)>float(AquaTrackTile)*.5-2.))continue;
        float2 q=printCentre(i)+d;
        float h=tracks.sample(tap,q).x;
        float2 dx=float2(.85,0.);
        float2 slope=float2(tracks.sample(tap,q+dx).x-tracks.sample(tap,q-dx).x,
                            tracks.sample(tap,q+dx.yx).x-tracks.sample(tap,q-dx.yx).x);
        if(h==0. && all(slope==0.))continue;
        float strength=1.-smoothstep(.00045,.00175,pixel);
        float roughness=.69+.59*noise(v.world.xz*1270.);
        // The base already includes grain detail, even in the road cache.
        // Relight only the change in slope, with a little occlusion in the pit.
        float3 n=normalize(v.normal);
        float3 cut=normalize(n-float3(slope.x,0.,slope.y)*(.74*roughness));
        float resolved=sandLight(cut,light)/sandLight(n,light)-1.+.078*clamp(h,-1.,0.);
        // Keep the track legible when opposite slopes merge into one pixel.
        float distant=dot(-slope,light.xz)*.62+min(h,0.)*.43+max(h,0.)*.28;
        float blend=smoothstep(.00029,.00071,pixel);
        c*=1.+strength*mix(resolved,clamp(distant,-.62,.44)*roughness,blend);
    }
    return c;
}

// Keep the moving camera's pavement out of the much larger, general
// material shader. Both the live surface and the cached one use this light.
float4 illuminateRoad(float3 c,Surface v,constant AquaFrame& f,float pixel,
                      constant AquaSwimmerShadow *swimmers,texture2d<half> film,
                      constant float4 *patches,texture2d<half> tracks,
                      depth2d<float> shadow,texture2d<half> curvature,texture2d<float> line,
                      constant AquaWindPacket* packets){
    float3 p=v.world;
    c=trackedSand(c,v,pixel,f.light.xyz,patches,tracks);
    float shadeAmount=shade(p,normalize(v.normal),false,shadow,f);
    c+=caustic(p,f,pixel,curvature,line,packets);
    if(p.y<0.)c*=swimmerLighting(p,f,swimmers,film,true,shadeAmount);
    c*=mix(float3(1.),float3(.51,.575,.665),shadeAmount*.72);
    return float4(mix(c,float3(.81,.88,.955),morningHaze(p,f)),p.y);
}

fragment float4 liveRoad(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                         constant AquaWindPacket* packets [[buffer(7)]],
                         texture2d<float> cracks [[texture(24)]],
                         constant AquaSwimmerShadow *swimmers [[buffer(2)]],texture2d<half> film [[texture(21)]],
                         constant float4 *patches [[buffer(3)]],texture2d<half> tracks [[texture(22)]],
                         depth2d<float> shadow [[texture(0)]],
                         texture2d<half> curvature [[texture(14)]],texture2d<float> line [[texture(15)]],
                         texture2d<float> asphalt [[texture(8)]],texture2d<float> asphaltDetail [[texture(9)]],
                         texture2d<float> silt [[texture(10)]],texture2d<float> siltDetail [[texture(11)]],
                         texture2d<float> humus [[texture(12)]],texture2d<float> soilDetail [[texture(13)]]){
    float3 view=normalize(f.eyeTime.xyz-v.world);
    float pixel=max(.00006,length(fwidth(v.world.xz))*.64);
    float3 c=roadMaterial(v,normalize(v.normal),view,f.light.xyz,pixel,cracks,
                          asphalt,asphaltDetail,silt,siltDetail,humus,soilDetail);
    return illuminateRoad(c,v,f,pixel,swimmers,film,patches,tracks,shadow,curvature,line,packets);
}

// Match the original MSAA coverage even on the broken edge of a hollow.
fragment float4 litRoad(Surface v [[stage_in]],uint mask [[sample_mask]],
                        constant AquaWindPacket* packets [[buffer(7)]],
                        uint face [[primitive_id]],constant AquaFrame& f [[buffer(1)]],
                        constant AquaSwimmerShadow *swimmers [[buffer(2)]],texture2d<half> film [[texture(21)]],
                        constant float4 *patches [[buffer(3)]],texture2d<half> tracks [[texture(22)]],
                        depth2d<float> shadow [[texture(0)]],texture2d_ms<half> road [[texture(19)]],
                        texture2d<half> curvature [[texture(14)]],texture2d<float> line [[texture(15)]]){
    float3 p=v.world;
    // Another face can hide just the first sample at a steep lip.
    // Match the triangle without running the whole shader per sample.
    uint2 xy=uint2(v.clip.xy);
    half4 cached=road.read(xy,ctz(max(mask,1u)));
    // A half stores all integers through 2048 exactly. This tag only
    // distinguishes adjacent folds, not faces across the entire street.
    mask &= mask-1u;
    while(mask && cached.a!=half(face&2047u)){
        cached=road.read(xy,ctz(mask));
        mask &= mask-1u;
    }
    float3 c=float3(cached.rgb);
    float pixel=max(.00006,length(fwidth(p.xz))*.64);
    return illuminateRoad(c,v,f,pixel,swimmers,film,patches,tracks,shadow,curvature,line,packets);
}

fragment float4 surface(Surface v [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                        constant AquaWindPacket* packets [[buffer(7)]],
                        constant AquaSwimmerShadow *swimmers [[buffer(2)]],texture2d<half> film [[texture(21)]],
                        constant uint& reflection [[buffer(4)]],
                        depth2d<float> shadow [[texture(0)]],
                        texture2d<float> flats [[texture(1)]],
                        texture2d<half> dawn [[texture(2)]],texture2d<half> nextSky [[texture(3)]],
                        texture2d<float> poleColor [[texture(4)]],
                        texture2d<float> poleDetail [[texture(5)]],
                        texture2d<float> zinc [[texture(6)]],texture2d<float> plates [[texture(7)]],
                        texture2d<float> asphalt [[texture(8)]],texture2d<float> asphaltDetail [[texture(9)]],
                        texture2d<float> humus [[texture(12)]],texture2d<float> soilDetail [[texture(13)]],
                        texture2d<half> curvature [[texture(14)]],
                        texture2d<float> line [[texture(15)]],
                        texture2d<float> barkColor [[texture(16)]],
                        texture2d<float> barkDetail [[texture(17)]],
                        texture2d<float> pigmentMap [[texture(18)]],
                        texture2d<float> fallen [[texture(23)]]) {
    float3 p=v.world;
    // Only the direct view needs physical height. In the mirror, opaque
    // samples resolve against transparent black to give premultiplied RGB.
    float alpha=reflection?1.:p.y;
    float3 n=normalize(v.normal);
    float3 view=normalize(f.eyeTime.xyz-p),light=f.light.xyz;
    if(v.kind==ShoreUnderstorey){
        // Shaded ground through small gaps in the distant tree line.
        float3 grass=v.tint*(.76+.42*fbm(p.xz*.87)+.22*noise(p.xz*5.));
        return float4(mix(grass,float3(.81,.88,.955),morningHaze(p,f)),alpha);
    }
    if(v.kind==ShoreBuilding || v.kind==ShoreWindow || v.kind==ShoreRailing || v.kind==ShoreLaundry){
        // These blocks stand beyond the street shadow map. The atlas
        // carries recess shading, while the parapets catch direct sun.
        float sun=saturate(dot(n,light));
        float3 wall=v.tint*(float3(.705,.762,.825)+sun*float3(.48,.40,.32));
        if(v.kind==ShoreWindow){
            constexpr sampler panes(filter::linear,mip_filter::linear,address::clamp_to_edge);
            wall=v.tint*flats.sample(panes,v.uv).rgb*float3(.83,.86,.90);
        }else if(v.kind==ShoreRailing){
            // Integrate coverage over the pixel, including the coarser
            // reflection, instead of sampling each picket at its centre.
            float x=v.uv.x*24.;
            float w=max(.02,fwidth(x));
            float bars=(railIntegral(x+.5*w)-railIntegral(x-.5*w))/w;
            bars=mix(bars,.25,smoothstep(.35,.92,w));
            wall=mix(float3(.34,.35,.36)+.09*saturate(v.uv.y),wall,bars);
        }else if(v.kind==ShoreBuilding){
            wall*=agedPaint(p,n,v.uv);
        }
        float haze=morningHaze(p,f);
        return float4(mix(wall,float3(.81,.88,.955),haze),alpha);
    }
    float3 halfway=normalize(light+view);
    float diffuse=saturate(dot(n,light)),spec=saturate(dot(n,halfway));
    float3 c=v.tint;
    float pixel=max(.00006,length(fwidth(p.xz))*.64);
    float shadeAmount=shade(p,n,v.kind==ShoreBark || v.kind==ShorePole,shadow,f);
    if(v.kind==ShoreCrownLeaf){
        c=crownLeaf(v,n,view,light,shadeAmount);
        return float4(mix(c,float3(.81,.88,.955),morningHaze(p,f)),alpha);
    }else if(v.kind==ShoreTwig){
        float fibre=noise(v.local.xz*145.+v.local.y*87.)-.5;
        c=(c+.097*fibre)*(.695+.16*n.y+.38*diffuse);
    }else if(v.kind==ShoreManhole){
        c=ironCover(v,n,view,light,pixel,zinc);
    }else if(v.kind==ShoreCurb){
        // The kerb has a finer cast surface than the road and stays damp at its foot.
        float3 flecks=stoneFace(p/.82,n,poleColor)-float3(.683,.655,.62);
        float wet=1.-smoothstep(.006,.082,v.uv.x+.022*(noise(p.xz*32.)-.5));
        float joint=1.-smoothstep(0.,.014,abs(fract(v.uv.y)-.5));
        c=(c+flecks*1.24)*(.67+.49*diffuse)*(1.-.18*joint);
        c*=mix(float3(1.),float3(.59,.65,.56),wet);
        c=kerbMoss(c,p,n,joint,flecks.g,humus);
    }else if(v.kind==ShoreBark){
        c=barkSurface(v,n,light,view,barkColor,barkDetail);
    }else if(v.kind==ShoreShootLeaf){
        float rib=1.-smoothstep(.0,.055+fwidth(v.uv.x),abs(v.uv.x-.5));
        c*=.71+.31*abs(dot(n,light))+.11*v.uv.y;
        c+=.083*rib+.047*(noise(v.local.xz*173.)-.5)+.038*pow(spec,21.);
    }else if(v.kind==ShoreCutWood){
        // Weathered end grain, radial checks and a raised dark bark collar.
        float2 q=v.uv;
        float r=length(q);
        float grain=noise(q*17.+p.xz);
        float ring=length(q+float2(.11,-.06))+.032*grain;
        float detail=1.-smoothstep(.012,.065,fwidth(ring));
        float checks=abs(q.x+.46*q.y+.038*(grain-.5));
        float split=(1.-smoothstep(.007,.024,checks))*smoothstep(.18,.54,r);
        float wood=1.+detail*(.047*sin(63.*ring)-.39*split)+.14*(grain-.5);
        float rim=smoothstep(.62,.80,r+.09*(grain-.5));
        c=mix(c*wood,float3(.315,.275,.208)*(.81+.32*grain),rim);
        c*=(.73+.37*diffuse)*(1.-.29*exp(-18.*abs(r-.69)));
    }else if(v.kind==ShoreSoil){
        c=forestFloor(p,n,light,v.uv,v.local.y,humus,soilDetail);
    }else if(v.kind==ShoreButterbur){
        float ribs=pow(saturate(1.-abs(sin(5.5*v.uv.x))),5.);
        c*=.66+.36*abs(dot(n,light))+.20*v.uv.y;
        c+=.08*ribs+.04*pow(spec,24.)+.08*(noise(v.local.xz*140.)-.5);
    }else if(v.kind==ShorePole){
        c=poleSurface(v,n,view,light,poleColor,poleDetail);
    }else if(v.kind==ShoreSteel || v.kind==ShoreCable || v.kind==ShorePorcelain ||
             v.kind==ShoreEnamel || v.kind==ShoreTransformer){
        c=hardware(v,n,view,f,dawn,nextSky,zinc,plates);
    }else if(v.kind==ShoreStone || v.kind==ShoreGrit){
        bool grit=v.kind==ShoreGrit;
        float3 q=p/(grit?.16:.21);
        float3 grain=stoneFace(q,n,asphalt)-roadMean;
        float3 face=stoneNormal(q,n,asphaltDetail);
        float sun=saturate(dot(face,light));
        float glint=pow(saturate(dot(face,halfway)),28.);
        if(grit){
            c=mix(c,float3(.69,.635,.56),.34)+.6*grain;
            c*=(.66+.41*sun+.11*face.y)*(.75+.25*smoothstep(0.,.016,p.y));
        }else{
            c=(c+.74*grain)*(.68+.46*sun);
        }
        c+=.044*glint;
        c*=.71+.29*smoothstep(.43,.81,v.uv.y);
    }else if(v.kind==ShoreLitter){
        // The serrated outline and the fold along the midrib are
        // part of the mesh, so the atlas needs no alpha test.
        float3 lamina=fallen.sample(leafSampler,v.uv).rgb;
        float3 wet=max(lamina,float3(.22,.162,.064));
        float through=.085*saturate(dot(-n,light));
        c*=wet*(.62+.49*diffuse+.056*n.y+through);
        c+=float3(.06,.068,.07)*pow(spec,35.);
    }else if(trilobitePart(v)){
        c=trilobiteColor(v,n,view,light,pigmentMap);
    }else if(v.kind==ShoreAppendage || v.kind==ShoreEye || freeBlade(v.kind) ||
             v.kind==ShoreCuticle || v.kind==ShoreLobeRoot || v.kind==ShoreTailRoot ||
             v.kind==ShoreDorsalPlate || v.kind==ShoreSidePlate || v.kind==ShoreMouth){
        c=radiodontColor(v,n,view,light,pigmentMap,true,alpha,shadeAmount);
    }else if(v.kind==ShorePikaia){
        c=pikaiaColor(v,n,view,light,alpha);
    }
    c+=caustic(p,f,pixel,curvature,line,packets);
    bool bed=v.kind==ShoreLitter || v.kind==ShoreStone || v.kind==ShoreGrit;
    bool crawler=trilobitePart(v);
    if(p.y<0. && (bed || crawler || v.kind==ShorePikaia))
        c*=swimmerLighting(p,f,swimmers,film,bed,shadeAmount);
    c*=mix(float3(1.),float3(.51,.575,.665),shadeAmount*(v.kind==ShoreButterbur?.43:.65));
    c=mix(c,float3(.81,.88,.955),morningHaze(p,f));
    return float4(c,alpha);
}

float3 ring(float2 p,float age){
    float d=length(p);
    float x=d-age*.44;
    float envelope=smoothstep(0.,.12,age)*(1.-smoothstep(.42,1.7,age));
    float phase=136.*x;
    return .069*envelope*exp(-144.*x*x)*float3(p/max(.001,d)*sin(phase),.78*cos(phase));
}
// xy is surface slope. Its changing curvature also concentrates or
// disperses sunlight on the road, visible when looking straight down.
// Keep the outer support in walk::waves in sync with these cutoffs.
constant float footLimit=11., heelK=84., bowK=57.;
float3 footWave(float2 r,float d,float radius,float peak,float k) {
    float x=(d-radius)*k;
    if(abs(x)>footLimit)return float3(0.);
    float a=peak*exp(-.042*x*x)*smoothstep(0.,.075,d);
    return a*float3(r/max(d,.001)*sin(x),cos(x));
}
// Only trace an active arc. Skip open water in distance-sized strides
// so a circular ripple cannot reappear on the far side of an island.
float transmission(texture2d<float> line,float2 p,float2 source,float clearance){
    float d=distance(p,source);
    float2 dir=(source-p)/max(.001,d);
    float pass=1.;
    for(int i=0;i<10 && clearance<d-.005;i++){
        clearance+=.009;
        float gap=waterline(line,p+dir*clearance).x;
        pass=min(pass,smoothstep(0.,.008,gap));
        if(pass==0.)break;
        clearance+=gap;
    }
    return pass;
}
float3 stepWave(float2 p,float4 contact,float4 bow){
    float2 r=p-contact.xy, b=p-bow.xy;
    float d=length(r);
    // Only the water carried ahead by the toe forms a fast crest.
    float front=smoothstep(.03,.56,d-contact.z);
    return footWave(r,d,contact.z,contact.w,heelK)+footWave(b,length(b),bow.z,bow.w*front,bowK);
}
// Test each arc against the waterline from its own point of emission.
// A turn or dive by the animal must not move a wave's shadow.
float wakePath(float2 p,float2 source,Bank bank,texture2d<float> line,bool echo){
    if(echo){
        float side=bank.distance+dot(source-p,bank.normal);
        return bank.gain*smoothstep(0.,.035,side);
    }
    return transmission(line,p,source,bank.distance);
}
// The head raises a low pressure ridge. Each group of lobes sends
// a separate short arc outwards from where it rose, not where it is now.
float3 swimWave(float2 p,constant AquaWake& w,Bank bank,texture2d<float> line,bool echo){
    float2 samplePoint=echo?p-2.*bank.distance*bank.normal:p;
    float3 wave=0.;
    if(w.body.z>0.){
        float2 forward=w.axis.xy;
        float2 side=float2(-forward.y,forward.x);
        float2 q=(samplePoint-w.body.xy)/w.axis.z;
        float y=dot(q,side);
        float x=dot(q,forward)-.132+4.2*y*y;
        float a=w.body.z*exp(-485.*x*x-73.*y*y);
        if(a>.00001)a*=wakePath(p,w.body.xy,bank,line,echo);
        float2 n=normalize(forward+8.4*y*side);
        wave+=a*float3(n*sin(58.*x),1.08*cos(58.*x));
    }
    for(uint i=0;i<uint(w.axis.w);i++){
        float4 arc=w.arcs[i], ray=w.rays[i];
        float2 r=samplePoint-arc.xy;
        float d=length(r);
        float offset=d-arc.z;
        if(abs(offset)>.18)continue;
        float2 n=r/max(d,.001);
        float lobe=smoothstep(-.08,.91,dot(n,ray.xy));
        float a=arc.w*lobe*smoothstep(0.,.053,d);
        // Shorter crests lag the first crest and fade fastest.
        float kx=offset*ray.z;
        float phase=kx-(.012+.013*ray.w)*kx*kx;
        float packet=exp(-.031*kx*kx)*(1.-smoothstep(.13,.18,abs(offset)));
        if(a*packet>.00001){
            float path=wakePath(p,arc.xy,bank,line,echo);
            wave+=a*packet*path*float3(n*sin(phase),1.42*cos(phase));
        }
    }
    if(echo)wave.xy=reflect(wave.xy,bank.normal);
    return wave;
}
// Jitter displaces a sample by at most sqrt(2)*(.026+.005)/2 metres.
// Reflection preserves its length. Allow a little extra for rounding.
bool nearStep(float2 p,float4 contact,float4 bow){
    constexpr float slack=.023;
    return abs(length(p-contact.xy)-contact.z)<footLimit/heelK+slack ||
           abs(length(p-bow.xy)-bow.z)<footLimit/bowK+slack;
}
static_assert(AquaSplashes<=32 && AquaSplashes<=AquaWaveCount,"One bit and bow per footfall");
float3 contactWaves(float2 p,constant AquaFrame& f,constant AquaWaves& steps,
                    constant AquaWake *wakes,texture2d<float> line){
    float age=f.eyeTime.w-f.lightUp.z;
    bool tapped=f.lightUp.w>0. && age>=0. && age<1.7;
    float3 touch=0.;
    float3 wake=0.;
    // The three hollows are disjoint. Reject open water and deep swims
    // before looking up the shoreline or evaluating individual strokes.
    int animal=-1;
    for(int i=0;i<AquaSwimWakes;i++){
        float2 delta=p-wakes[i].body.xy;
        if(dot(delta,delta)<wakes[i].body.w)animal=i;
    }
    float2 delta=p-steps.ring.yz;
    bool feet=dot(delta,delta)<steps.ring.w;
    if(!feet && !tapped && animal<0)return 0.;
    Bank bank=bankAt(line,p);
    float2 n=bank.normal;
    // Evaluate the original expanding wave at the mirror point.
    // Its longer path supplies the delay, even when time is paused.
    float2 image=p-2.*bank.distance*n;
    if(tapped && waterline(line,f.lightUp.xy).x>.002){
        float2 source=f.lightUp.xy;
        if(abs(length(p-source)-.44*age)<.25){
            touch=ring(p-source,age)*transmission(line,p,source,bank.distance);
        }
        float side=bank.distance+dot(source-p,n);
        if(bank.gain>0. && side>0.){
            float3 echo=ring(image-source,age);
            echo.xy=reflect(echo.xy,n);
            touch+=echo*bank.gain*smoothstep(0.,.035,side);
        }
    }
    // Even within the bounding circle most points fall between crests.
    // Test the mirror separately so an echo can outlive the direct wave here.
    uint directMask=0,echoMask=0;
    if(feet){
        for(uint i=0;i<uint(steps.ring.x);i++){
            float4 contact=steps.splashes[i], bow=steps.trains[i];
            if(nearStep(p,contact,bow))directMask|=1u<<i;
            float side=bank.distance+dot(contact.xy-p,n);
            if(bank.gain>0. && side>0. && nearStep(image,contact,bow))echoMask|=1u<<i;
        }
    }
    if((directMask|echoMask)!=0){
        float2 jitter=float2(noise(p*4.),noise(p*6.+2.))-.5;
        float2 q=p+.026*jitter+.005*(noise(p*19.)-.5);
        float2 mirrorQ=image+reflect(q-p,n);
        // Visit only the remaining steps, in their original summation order.
        for(uint bits=directMask|echoMask;bits;bits&=bits-1){
            uint i=ctz(bits);
            float4 contact=steps.splashes[i], bow=steps.trains[i];
            if(directMask&(1u<<i)){
                float3 direct=stepWave(q,contact,bow);
                if(any(direct!=0.))wake+=direct*transmission(line,p,contact.xy,bank.distance);
            }
            if(echoMask&(1u<<i)){
                float side=bank.distance+dot(contact.xy-p,n);
                float3 echo=stepWave(mirrorQ,contact,bow);
                echo.xy=reflect(echo.xy,n);
                wake+=echo*bank.gain*smoothstep(0.,.035,side);
            }
        }
        wake.z*=.68+.46*jitter.x+.26*jitter.y;
    }
    if(animal>=0){
        constant AquaWake& w=wakes[animal];
        wake+=swimWave(p,w,bank,line,false);
        if(bank.gain>0.)wake+=swimWave(p,w,bank,line,true);
    }
    return touch+wake;
}
// Invert project() in metres along the camera ray. The water surface,
// rather than the refracted bed, ends the column of sunlit air.
float airLength(float z,float3 dir,constant AquaFrame& f) {
    float t=depthScale/((z+depthBias)*dot(dir,f.forward.xyz));
    return min(min(t,24.),f.eyeTime.y/max(.0001,-dir.y));
}

// Single scattering in the damp air along the wooded bank. Intersect
// the ray with a soft ellipsoid first so most pixels skip the march.
fragment half2 shafts(Screen in [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                      depth2d<float> shadow [[texture(0)]],depth2d<float> sceneZ [[texture(1)]],
                      texture2d<half> a [[texture(2)]],texture2d<half> b [[texture(3)]]) {
    constexpr sampler nearest(filter::nearest,address::clamp_to_edge);
    float3 dir=ray(in.uv,f);
    float end=airLength(sceneZ.sample(nearest,in.uv),dir,f);
    float mu=dot(dir,f.light.xyz);
    float3 radius=float3(5.2,3.65,7.9);
    float3 origin=(f.eyeTime.xyz-float3(-4.35,2.1,-7.))/radius;
    float3 axis=dir/radius;
    float inv=1./dot(axis,axis);
    float mid=-dot(origin,axis)*inv;
    float span=sqrt(max(0.,mid*mid+(1.-dot(origin,origin))*inv));
    float lo=max(0.,mid-span),hi=min(end,mid+span);
    if(hi<=lo || mu<=.12)return half2(0.,end);

    // A fixed sub-step phase breaks up bands without sparkling when paused.
    constexpr sampler cmp(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float phase=fract(52.982*fract(dot(in.clip.xy,float2(.06711056,.00583715))));
    constexpr int count=64;
    float step=(hi-lo)/count;
    float3 start=f.eyeTime.xyz+dir*(lo+step*phase);
    float3 q=shadowPosition(start,f);
    float3 dq=shadowPosition(start+dir*step,f)-q;
    // A nearby, higher blocker distinguishes a gap in foliage from
    // unobstructed daylight. Distribute this wider probe over the march.
    float2 offset=float2(.22,0.)/f.lightRight.w;
    float sum=0.;
    for(int i=0;i<count;i++,q+=dq) {
        float3 p=origin+axis*(lo+step*(i+phase));
        float density=1.-smoothstep(.10,1.,dot(p,p));
        float edge=1.-smoothstep(.68,.995,max(abs(q.x),abs(q.y)));
        float2 uv=q.xy*float2(.5,-.5)+.5;
        float lit=shadow.sample_compare(cmp,uv,q.z-.0002);
        float cover=1.-shadow.sample_compare(cmp,uv+offset,q.z-.065);
        offset=float2(-.737369*offset.x-.67549*offset.y,.67549*offset.x-.737369*offset.y);
        sum+=lit*edge*density*(.18+1.18*cover);
    }
    float sun=daylightDome(f.light.xyz,f,a,b).a;
    float forward=smoothstep(.12,.75,mu)*.068/(1.15-mu);
    return half2(sum*step*forward*mix(.4,1.,sun),end);
}

// Upsample from one ray per 3x3 pixels, favouring similar path lengths
// at the silhouettes of branches against the sky.
float shaftLight(float2 uv,float end,texture2d<half> air) {
    constexpr sampler s(filter::nearest,address::clamp_to_edge);
    float2 size=float2(air.get_width(),air.get_height());
    float2 p=uv*size-.5,blend=fract(p);
    float sum=0.,weight=0.;
    for(int i=0;i<4;i++){
        float2 offset=float2(i&1,i>>1);
        float2 sample=float2(air.sample(s,(floor(p)+offset+.5)/size).rg);
        float2 w=mix(1.-blend,blend,offset);
        float dz=(sample.y-end)/(.25+.10*end);
        float tap=w.x*w.y/(1.+dz*dz);
        sum+=tap*sample.x;
        weight+=tap;
    }
    return sum/max(.005,weight);
}
// Small tangent plane centred on the sun. A fixed angular footprint keeps
// the bloom round even near a corner of a wide-angle view.
constant float sunWidth=.64;
float3x3 sunBasis(float3 sun) {
    float3 x=normalize(float3(-sun.z,0.,sun.x));
    return float3x3(x,cross(sun,x),sun);
}
kernel void extractSun(uint2 id [[thread_position_in_grid]],constant AquaFrame& f [[buffer(0)]],
                       texture2d<float> world [[texture(0)]],texture2d<half,access::write> out [[texture(1)]]) {
    constexpr sampler s(filter::linear,address::clamp_to_zero);
    float2 xy=((float2(id)+.5)/float(out.get_width())-.5)*sunWidth;
    float3 d=sunBasis(f.light.xyz)*float3(xy,1.);
    float z=dot(d,f.forward.xyz);
    float source=0.;
    if(z>0. && dot(xy,xy)<.15*.15){
        float2 uv=.5+float2(dot(d,f.rightAspect.xyz)/f.rightAspect.w,-dot(d,f.upTan.xyz))*(.5/(z*f.upTan.w));
        float2 texel=.55/float2(world.get_width(),world.get_height());
        // Threshold before filtering so a slit in the canopy can still shine.
        for(int i=0;i<4;i++){
            float2 offset=float2(i&1,i>>1)*2.-1.;
            float3 c=world.sample(s,uv+offset*texel,level(0)).rgb;
            source+=max(0.,dot(c,float3(.43,.49,.08))-.78);
        }
        source*=.25*(1.-smoothstep(.065,.15,length(xy)));
    }
    out.write(half4(source),id);
}
float sunLobe(texture2d<half> glow,float2 uv,int mip){
    constexpr sampler s(filter::linear,mip_filter::nearest,address::clamp_to_zero);
    float radius=.5/float(glow.get_width(mip));
    half sum=0.;
    for(int i=0;i<4;i++){
        float2 offset=float2(i&1,i>>1)*2.-1.;
        sum+=glow.sample(s,uv+offset*radius,level(mip)).r;
    }
    return float(sum)*.25;
}
// A small optical scattering kernel. The world alpha separates open sky
// from the street (all below 32 m), even in an antialiased silhouette.
// Keep the pattern fixed and symmetric to avoid crawling on thin wires.
float skyAperture(texture2d<float> world,float2 uv,float tanHalfFov){
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    float2 size=float2(world.get_width(),world.get_height());
    // Fold neighbouring Gaussian weights into bilinear pairs. This covers
    // all 9x9 pixels at every zoom, without holes at large drawable sizes.
    float sigma=clamp(.0012*size.y/tanHalfFov,1.15,2.7);
    float4 g=exp(-.5*float4(1.,4.,9.,16.)/(sigma*sigma));
    float nearSum=g.x+g.y,farSum=g.z+g.w;
    float inner=1.+g.y/nearSum,outer=3.+g.w/farSum;
    float offset[5]={-outer,-inner,0.,inner,outer};
    float weight[5]={farSum,nearSum,1.,nearSum,farSum};
    float total=1.+2.*(nearSum+farSum);
    float visible=0.;
    for(int j=0;j<5;j++){
        for(int i=0;i<5;i++){
            float2 q=uv+float2(offset[i],offset[j])/size;
            float height=world.sample(s,q,level(0.)).a;
            visible+=weight[i]*weight[j]*saturate((height-32.)/(skyHeight-32.));
        }
    }
    return visible/(total*total);
}
float3 skySpill(float3 c,float2 uv,float3 dir,float bloom,constant AquaFrame& f,
                texture2d<float> world,texture2d<half> a,texture2d<half> b){
    float visible=skyAperture(world,uv,f.upTan.w);
    if(visible<=0.)return c;
    // The cloud directly behind a fine edge supplies its colour. The
    // separate solar bloom already spreads light close to the sun.
    float3 source=saturate(skyLight(dir,f,a,b));
    float light=dot(source,float3(.2126,.7152,.0722));
    float contrast=light-dot(c,float3(.2126,.7152,.0722));
    float gain=.065+.36*smoothstep(.57,.97,light);
    gain*=smoothstep(.06,.48,contrast)*(1.-smoothstep(0.,.15,bloom));
    // Bias the extra response toward dark silhouettes surrounded by sky.
    // A smaller patch drifts downwind across the sky dome, so adjacent
    // stretches of a wire soften in succession without moving the edge.
    float edge=smoothstep(.27,.51,contrast)*smoothstep(.085,.38,visible);
    float t=f.eyeTime.w;
    float slow=noise((dir.xy+.4*dir.z)*3.6+float2(.48,-.31)*t);
    float2 dome=dir.xz*rsqrt(1.+dir.y);
    float drift=noise(dome*11.-float2(.86,-.27)*t);
    float response=mix(.92+.16*slow,.80+.39*slow+.55*drift,edge);
    return mix(c,source,visible*gain*response);
}
// Independent, unit-variance samples for three successive grain patterns.
// Pixel coordinates keep them off the world geometry and out of reflections.
float grainSample(uint2 pixel,uint3 seeds,float3 weights){
    uint3 h=(pixel.x*1597334677u+pixel.y*3812015801u)^seeds;
    h=(h^(h>>16))*0x7feb352du;
    h=(h^(h>>15))*0x846ca68bu;
    float3 values=float3(h>>8)*(1./16777216.)-.5;
    return dot(values,weights)*sqrt(12.);
}
float filmGrain(uint2 pixel,float time,float luminance){
    // Quadratic B-spline in simulation time. Normalise the power so the
    // grain doesn't pulse as we cross from one pattern to the next.
    float clock=time*22.;
    float t=fract(clock);
    float3 weights=normalize(float3(.5*(1.-t)*(1.-t),.5+t-t*t,.5*t*t));
    uint3 seeds=(uint(clock)+uint3(0,1,2))*2798796415u;
    // Give adjacent pixels a little shared grain without a repeating tile.
    uint2 dx=uint2(1,0),dy=uint2(0,1);
    float neighbors=grainSample(pixel-dx,seeds,weights)+grainSample(pixel+dx,seeds,weights)
                   +grainSample(pixel-dy,seeds,weights)+grainSample(pixel+dy,seeds,weights);
    float grain=.933*grainSample(pixel,seeds,weights)+.18*neighbors;
    float response=smoothstep(.01,.19,luminance)*(1.-smoothstep(.45,.99,luminance));
    return grain*response;
}
// One workgroup meters a centre-weighted 64 x 32 grid. Use the flat
// reflection for water so tiny moving glints never drive the whole image.
// History holds scene time, displayed gain, remaining lag and last target.
kernel void adaptEye(constant AquaFrame& f [[buffer(0)]],device float4& history [[buffer(1)]],
                     constant float2& lens [[buffer(2)]],device float& focusDistance [[buffer(3)]],
                     texture2d<float> world [[texture(0)]],texture2d<float> mirror [[texture(1)]],
                     depth2d<float> sceneZ [[texture(2)]],
                     uint id [[thread_index_in_threadgroup]]){
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    threadgroup float4 sums[256];
    float2 sum=0.;
    for(uint i=id;i<2048;i+=256){
        float2 uv=(float2(i%64,i/64)+.5)/float2(64.,32.);
        float4 scene=world.sample(s,uv,level(0.));
        float3 c=scene.rgb;
        if(scene.a<0.){
            float grazing=saturate(1.+ray(uv,f).y);
            float reflection=.086+.73*grazing*grazing*grazing*grazing;
            float4 reflected=mirror.sample(s,uv,level(0.));
            float3 estimate=reflected.rgb+(1.-reflected.a)*float3(.61,.80,1.);
            c=mix(c,estimate,reflection*smoothstep(0.,.0015,-scene.a));
        }
        float2 p=uv*2.-1.;
        float weight=1./(1.+2.*dot(p,p));
        float luma=clamp(dot(c,float3(.2126,.7152,.0722)),.10,1.);
        sum+=weight*float2(luma,1.);
    }
    // Average optical power over a small patch, not a single moving leaf
    // or wire. When looking beyond the verge, keep a street-scale focus
    // instead of bringing the whole skyline into perfect focus.
    float2 meter=0.;
    if(lens.x==0.){
        float2 p=(float2(id%16,id/16)-7.5)/8.;
        float2 uv=.5+.066*p/float2(f.rightAspect.w,1.);
        constexpr sampler point(filter::nearest,address::clamp_to_edge);
        float z=sceneZ.sample(point,uv,level(0.));
        float power=clamp((z+depthBias)/depthScale,1./4.2,1./.3);
        meter=float2(power,1.)/(1.+3.*dot(p,p));
    }
    sums[id]=float4(sum,meter);
    for(uint stride=128;stride>0;stride>>=1){
        threadgroup_barrier(mem_flags::mem_threadgroup);
        if(id<stride)sums[id]+=sums[id+stride];
    }
    if(id==0){
        if(lens.x>0.)focusDistance=lens.x;
        else {
            float power=sums[0].z/sums[0].w;
            float t=focusDistance>0.?lens.y:1.;
            focusDistance=1./mix(1./max(.25,focusDistance),power,t);
        }
        float light=sums[0].x/sums[0].y;
        // Display-like units. Preserve normal daylight and limit both
        // extremes so a deep shadow stays dark and the sky stays bright.
        float target=1.+.090*(1.-smoothstep(.23,.49,light))-.108*smoothstep(.49,.78,light);
        float now=f.eyeTime.w;
        // Start fully adapted, and freeze even the transient on pause.
        if(history.x<0.){
            history=float4(now,target,0.,target);
        }else if(now>history.x){
            // Rebase the lag on the new target without feeding the extra
            // contrast back into the next frame. Only 5% remains after
            // two seconds looking into light or five looking into shade.
            float lag=history.z+(history.w-target);
            float seconds=lag>0.?2.:5.;
            lag*=exp(log(.05)*(now-history.x)/seconds);
            // Double the transient for ordinary changes of view. Limit
            // the extra gain on extreme cuts to protect highlight detail.
            float gain=target+lag+clamp(lag,-.11,.11);
            history=float4(now,gain,lag,target);
        }
    }
}
// A thin layer of drifting air across the sightline to the distant flats.
// Sample it in world space so a pan doesn't drag the ripples along.
float2 skylineRefraction(float2 uv,float3 dir,float z,constant AquaFrame& f,
                         depth2d<float> sceneZ){
    float axial=dot(dir,f.forward.xyz);
    if(dir.y<.01 || dir.y>.24 || (z+depthBias)*axial>depthScale/105.)return uv;
    float3 p=f.eyeTime.xyz+dir*62.;
    float t=f.eyeTime.w;
    float2 a=float2(dot(p.xz,float2(.84,.54)),p.y);
    float2 b=float2(dot(p.xz,float2(-.54,.84)),p.y);
    float2 drift=1.42*(noise3(a*float2(.65,1.45)-t*float2(.63,.49)).xy-.5)
                +.78*(noise3(b*float2(1.51,3.18)+t*float2(.86,-1.37)).yz-.5);
    float2 size=float2(sceneZ.get_width(),sceneZ.get_height());
    float2 offset=drift*float2(.46,1.)*min(.68,.00038*size.y/f.upTan.w);

    // Check all four texels of the displaced bilinear footprint. Reversed
    // Z selects the nearest one, including a wire silhouetted on the roof.
    constexpr sampler nearest(address::clamp_to_edge,filter::nearest);
    float4 depths=sceneZ.gather(nearest,uv+offset/size);
    float closest=max(z,max(max(depths.x,depths.y),max(depths.z,depths.w)));
    if(closest==0.)return uv;
    float distance=depthScale/((closest+depthBias)*axial);
    float strength=smoothstep(105.,191.,distance)*smoothstep(.01,.05,dir.y);
    return uv+offset*strength/size;
}

// Four symmetric bilinear taps form a normalized 3x3 binomial filter.
// In the direct view use only RGB, keeping physical height unfiltered.
// In reflections, filter coverage and premultiplied colour together.
float4 focusDetail(texture2d<float> image,float2 uv,float4 center,float amount){
    if(amount<=0.)return center;
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    float2 d=.5/float2(image.get_width(),image.get_height());
    float2 e=float2(d.x,-d.y);
    float4 sum=image.sample(s,uv+d)+image.sample(s,uv-d)
              +image.sample(s,uv+e)+image.sample(s,uv-e);
    return mix(center,.25*sum,amount);
}
// Where ripples compress the image, integrate over the screen pixel's
// projected footprint instead of picking one point on a distant wire.
float4 reflectionDetail(texture2d<float> image,float2 uv,float focus){
    constexpr sampler s(filter::linear,mip_filter::linear,address::clamp_to_edge,max_anisotropy(4));
    float2 dx=dfdx(uv),dy=dfdy(uv);
    float4 center=image.sample(s,uv,gradient2d(dx,dy));
    float2 size=float2(image.get_width(),image.get_height());
    float span=max(length(dx*size),length(dy*size));
    if(span>=2.)return center;
    return focusDetail(image,uv,center,focus*(1.-smoothstep(.85,2.,span)));
}
float4 finishFrame(float3 c,uint2 pixel,constant AquaFrame& f){
    if(f.light.w>0.){
        float luminance=dot(saturate(c),float3(.2126,.7152,.0722));
        c+=f.light.w*filmGrain(pixel,f.eyeTime.w,luminance);
    }
    return float4(saturate(c),1.);
}

// Scale depth blur in both the street and its reflection, independently
// of the eye's small, time-varying focus drift.
constant float depthBlurStrength=.85;
// Direct sunlight reflected by a moving surface. The fine ripples are
// below the resolution of the shared wind field; resolve them only in
// the narrow angular neighbourhood of the sun.
float sunGlints(float2 p,float3 dir,float2 slope,float3 reflected,float activity,
                float openSky,constant AquaFrame& f,texture2d<half> a,
                texture2d<half> b,depth2d<float> sunMap){
    float3 sun=f.light.xyz;
    float3 delta=reflected-sun;
    float separation=dot(delta,delta);
    float2 dx=dfdx(p),dy=dfdy(p);
    if(separation>.04)return 0.;

    // Use the light path at water level, not the shadow on the bed.
    float3 q=shadowPosition(float3(p.x,0.,p.y),f);
    constexpr sampler test(coord::normalized,address::clamp_to_edge,filter::linear,compare_func::less_equal);
    float lit=sunMap.sample_compare(test,q.xy*float2(.5,-.5)+.5,q.z-.00022);
    float edge=smoothstep(.9,.99,max(abs(q.x),abs(q.y)));
    float light=mix(lit,openSky,edge)*daylightDome(sun,f,a,b).a;
    if(light<=.001)return 0.;

    // Gravity-capillary dispersion in metres (14–27 mm). Short oblique
    // crests run through the longer wind packets and travelling wakes.
    constexpr float4 kx=float4(214.,307.,181.,402.);
    constexpr float4 kz=float4(-91.,46.,-326.,195.);
    const float4 k=sqrt(kx*kx+kz*kz);
    const float4 omega=sqrt(k*(9.81+.000073*k*k));
    float4 phase=kx*p.x+kz*p.y-omega*f.eyeTime.w+float4(.7,4.3,1.6,5.2);
    float4 stepX=kx*dx.x+kz*dx.y,stepY=kx*dy.x+kz*dy.y;
    float4 gain=1.-smoothstep(1.25,3.14,max(abs(stepX),abs(stepY)));
    float4 weight=activity*float4(.014,.012,.011,.008)*gain/k;
    // Approximate a short exposure. Fast moving glints should leave a
    // faint streak instead of jumping between unrelated bright pixels.
    float sum=0.;
    #pragma unroll
    for(int i=-1;i<=1;++i){
        float4 wave=weight*sin(phase+omega*(float(i)*.004));
        float2 facet=slope+float2(dot(kx,wave),dot(kz,wave));
        float3 difference=reflect(dir,normalize(float3(facet.x,1.,facet.y)))-sun;
        float d2=dot(difference,difference);
        // Small solar image softened by the lens, with a fainter halo.
        float core=1.55*exp(-d2*23500.);
        float spill=.185*exp(-d2*1750.);
        sum+=(core+spill)*(i==0?.46:.27);
    }
    return light*(sum+.042*exp(-separation*230.));
}

fragment float4 water(Screen in [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                      constant AquaWindPacket* packets [[buffer(7)]],
                      constant AquaWaves& steps [[buffer(2)]],
                      constant AquaWake *wakes [[buffer(3)]],
                      constant float2& exposure [[buffer(4)]],
                      constant float& focusMix [[buffer(5)]],
                      constant float& focusDistance [[buffer(6)]],
                      texture2d<float> world [[texture(0)]],texture2d<float> mirror [[texture(1)]],
                      texture2d<half> a [[texture(2)]],texture2d<half> b [[texture(3)]],
                      texture2d<half> air [[texture(4)]],depth2d<float> sceneZ [[texture(5)]],
                      texture2d<half> glow [[texture(6)]],texture2d<half> slope [[texture(7)]],
                      texture2d<float> line [[texture(8)]],
                      depth2d<float> sunMap [[texture(9)]]) {
    constexpr sampler samp(filter::linear,address::clamp_to_edge);
    float4 scene=world.sample(samp,in.uv);
    float3 c=scene.rgb;
    float3 dir=ray(in.uv,f);
    float z=sceneZ.read(uint2(in.clip.xy));
    if(scene.a<0. && dir.y<-.001) {
        float distance=-f.eyeTime.y/dir.y;
        float2 p=f.eyeTime.xz+distance*dir.xz;
        float3 wake=contactWaves(p,f,steps,wakes,line);
        float4 wind=windSample(p,f,slope,line,packets,false);
        float2 grad=wind.xy+wake.xy;
        float3 normal=normalize(float3(grad.x,1.,grad.y));
        float3 reflected=reflect(dir,normal);
        float2 scale=float2(1./f.rightAspect.w,-1.)*(.5/f.upTan.w);
        float3 virtualRay=reflected*float3(1,-1,1);
        float2 offset=float2(dot(virtualRay,f.rightAspect.xyz),dot(virtualRay,f.upTan.xyz));
        float2 uv=.5+offset*scale/max(.1,dot(virtualRay,f.forward.xyz));
        // Keep the sky halo, but evaluate the solar disc just once,
        // on the short ripples that split its image.
        float3 sky=skyLight(reflected,f,a,b,false);
        // The mirror is half resolution, so a tap spans twice the distance.
        // The reflected street lies beyond the focal plane of the
        // puddle. Soften its virtual image independently of the bottom.
        float reflectionMix=.25*focusMix;
        if(focusDistance>0.)reflectionMix+=depthBlurStrength*.67;
        // Filter coverage and colour together before filling the uncovered
        // fraction with the sky in the direction of this wave.
        float4 detail=reflectionDetail(mirror,uv,reflectionMix);
        float3 env=detail.rgb+(1.-detail.a)*sky;
        float2 bend=float2(dot(grad,f.rightAspect.xz),dot(grad,f.upTan.xz));
        float2 bent=in.uv+bend*scale*scene.a/max(distance,.14)*.57;
        float4 below=world.sample(samp,bent);
        float3 bottom=focusDetail(world,below.a<0.?bent:in.uv,below.a<0.?below:scene,focusMix).rgb;
        bottom*=1.+clamp(wake.z,-.22,.30)*smoothstep(0.,.045,-scene.a);
        float fresnel=pow(1.-saturate(-dot(dir,normal)),4.);
        float coverage=smoothstep(.0,.0015,-scene.a);
        float depth=max(0.,-scene.a-.10);
        float3 attenuated=bottom*exp(-float3(1.42,.53,.30)*depth);
        float3 submerged=mix(attenuated,float3(.49,.625,.65),saturate(-scene.a*.88));
        float3 color=mix(submerged,env,.086+.73*fresnel);
        color+=max(env-.94,0.)*(.105+.35*fresnel);
        float activity=saturate(wind.w+12.*length(wake.xy));
        float glitter=sunGlints(p,dir,grad,reflected,activity,1.-detail.a,f,a,b,sunMap);
        color+=float3(1.,.96,.89)*glitter;
        c=mix(c,color,coverage);
    }else{
        float2 uv=skylineRefraction(in.uv,dir,z,f,sceneZ);
        if(any(uv!=in.uv))c=world.sample(samp,uv,level(0.)).rgb;
        c=focusDetail(world,uv,float4(c,scene.a),focusMix).rgb;
    }
    float mu=dot(dir,f.light.xyz);
    float bloom=0.;
    if(f.focus.z>0. && mu>f.focus.z){
        float2 pos=.5+(dir*sunBasis(f.light.xyz)).xy/(mu*sunWidth);
        bloom=1.6*sunLobe(glow,pos,2)+2.1*sunLobe(glow,pos,4)+1.6*sunLobe(glow,pos,5);
        bloom*=smoothstep(f.focus.z,.989,mu);
        // The narrow core of the lens response also softens silhouettes.
        // Keep it local to the light leaking through real gaps.
        if(bloom>.01){
            float2 pixel=1./float2(world.get_width(),world.get_height());
            float2 radius=pixel*clamp(.00135*world.get_height()/f.upTan.w,1.2,5.);
            float3 soft=0.;
            for(int i=0;i<8;i++){
                float theta=float(i)*2.4;
                float2 delta=radius*sqrt((float(i)+.5)/8.)*float2(cos(theta),sin(theta));
                soft+=min(world.sample(samp,in.uv+delta).rgb,1.);
            }
            c=mix(c,soft*.125,.88*(1.-exp(-2.6*(bloom-.01))));
        }
    }
    if(f.lightRight.y>0. && dir.y>0. && scene.a<skyHeight-1. && bloom<.15){
        c=skySpill(c,in.uv,dir,bloom,f,world,a,b);
    }
    if(mu>.12){
        float light=shaftLight(in.uv,airLength(z,dir,f),air);
        c+=saturate(1.-c)*float3(1.,.955,.815)*(1.-exp(-light));
    }
    if(bloom>0.){
        c+=saturate(1.09-c)*(1.-exp(-bloom*float3(1.08,1.,.86)));
    }
    float2 uv=in.uv-.5;
    c*=1.025-.15*dot(uv,uv);
    c=mix(float3(dot(c,float3(.22,.7,.08))),c,1.09);
    // Ease off positive gain near white. Preserve the brilliant sun core
    // while allowing detail just above display white to reappear in clouds.
    float lift=exposure.y-1.;
    float peak=max(c.r,max(c.g,c.b));
    float protect=lift>0.?smoothstep(.72,1.,peak):smoothstep(1.02,1.20,peak);
    c*=1.+lift*(1.-protect);
    if(focusDistance<=0.)return finishFrame(c,uint2(in.clip.xy),f);
    // Signed circle of confusion in pixels. Reversed Z is already affine
    // in inverse distance, including the refracted image below the surface.
    // Keep a forgiving sharp zone around the whole animal and its shadow.
    float error=1.-focusDistance*(z+depthBias)/depthScale;
    float aperture=min(3.95,.00365*world.get_height()*sqrt(.49/f.upTan.w));
    float radius=depthBlurStrength*aperture*smoothstep(.12,1.,abs(error));
    return float4(c,copysign(radius,error));
}

// Gather after water, shafts and glare, before grain. Paired samples keep
// contrast centred on thin wires, with no temporal jitter while walking.
fragment float4 develop(Screen in [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                        texture2d<half> image [[texture(0)]]){
    constexpr sampler s(filter::linear,address::clamp_to_edge);
    uint2 pixel=uint2(in.clip.xy);
    half4 center=image.read(pixel);
    float radius=abs(float(center.a));
    if(radius<.25)return finishFrame(float3(center.rgb),pixel,f);
    // Group the lobes of a soft, symmetric aperture in bilinear pairs.
    // At full radius the four offsets cover every pixel from -3 to +3.
    float2 step=radius/float2(image.get_width(),image.get_height());
    const float offset[]={-.62,-.18,.18,.62};
    const half lobe[]={.43h,1.h,1.h,.43h};
    half3 sum=0.h;
    half weight=0.h;
    for(int y=0;y<4;y++){
        for(int x=0;x<4;x++){
            float2 d=float2(offset[x],offset[y]);
            half4 tap=image.sample(s,in.uv+step*d,level(0.));
            // A sharp foreground object must not paint its colour into
            // the sky behind it. A soft near edge can pick up background.
            float reach=center.a<0.h?1.:smoothstep(-.25,.55,abs(float(tap.a))-radius*length(d));
            half w=half(reach)*lobe[x]*lobe[y];
            sum+=w*tap.rgb;
            weight+=w;
        }
    }
    // Retain the centre at isolated depth discontinuities.
    float3 c=mix(float3(center.rgb),float3(sum/max(weight,.001h)),
                 smoothstep(.25,1.,radius)*smoothstep(.001,1.,float(weight)));
    return finishFrame(c,pixel,f);
}
