#ifdef __METAL_VERSION__
#define WAKE_REF constant AquaWake&
uint firstContact(uint bits){return ctz(bits);}
#else
#define WAKE_REF AquaWake
uint firstContact(uint bits){return firstbitlow(bits);}
#endif

// xy = negative height gradient, z = light modulation, w = elevation
// in metres. Integrate the carrier at its local wave number, treating
// the packet envelope as slowly varying, just like wind curvature.
float4 ring(float2 p,float age){
    float d=length(p);
    float x=d-age*.44;
    float envelope=smoothstep(0.,.12,age)*(1.-smoothstep(.42,1.7,age));
    float phase=136.*x;
    return .069*envelope*exp(-144.*x*x)*float4(p/max(.001,d)*sin(phase),.78*cos(phase),cos(phase)/136.);
}
// xy is surface slope. Its changing curvature also concentrates or
// disperses sunlight on the road, visible when looking straight down.
// Keep the outer support in walk::waves in sync with these cutoffs.
AQUA_CONST float footLimit=11., heelK=84., bowK=57.;
float4 footWave(float2 r,float d,float radius,float peak,float k) {
    float x=(d-radius)*k;
    if(abs(x)>footLimit)return float4(0.,0.,0.,0.);
    float a=peak*exp(-.042*x*x)*smoothstep(0.,.075,d);
    return a*float4(r/max(d,.001)*sin(x),cos(x),cos(x)/k);
}
// Only trace an active arc. Skip open water in distance-sized strides
// so a circular ripple cannot reappear on the far side of an island.
float transmission(AQUA_IMAGE shoreline,float2 p,float2 source,float clearance){
    float d=distance(p,source);
    float2 dir=(source-p)/max(.001,d);
    float throughput=1.;
    for(int i=0;i<10 && clearance<d-.005;i++){
        clearance+=.009;
        float gap=waterline(shoreline,p+dir*clearance).x;
        throughput=min(throughput,smoothstep(0.,.008,gap));
        if(throughput==0.)break;
        clearance+=gap;
    }
    return throughput;
}
float4 stepWave(float2 p,float4 contact,float4 bow){
    float2 r=p-contact.xy, b=p-bow.xy;
    float d=length(r);
    // Only the water carried ahead by the toe forms a fast crest.
    float front=smoothstep(.03,.56,d-contact.z);
    return footWave(r,d,contact.z,contact.w,heelK)+footWave(b,length(b),bow.z,bow.w*front,bowK);
}
// Test each arc against the waterline from its own point of emission.
// A turn or dive by the animal must not move a wave's shadow.
float wakePath(float2 p,float2 source,Bank bank,AQUA_IMAGE shoreline,bool echo){
    if(echo){
        float side=bank.distance+dot(source-p,bank.normal);
        return bank.gain*smoothstep(0.,.035,side);
    }
    return transmission(shoreline,p,source,bank.distance);
}
// The head raises a low pressure ridge. Each group of lobes sends
// a separate short arc outwards from where it rose, not where it is now.
float4 swimWave(float2 p,WAKE_REF w,Bank bank,AQUA_IMAGE shoreline,bool echo){
    float2 samplePoint=echo?p-2.*bank.distance*bank.normal:p;
    float4 wave=0.;
    if(w.body.z>0.){
        float2 forward=w.axis.xy;
        float2 side=float2(-forward.y,forward.x);
        float2 q=(samplePoint-w.body.xy)/w.axis.z;
        float y=dot(q,side);
        float x=dot(q,forward)-.132+4.2*y*y;
        float a=w.body.z*exp(-485.*x*x-73.*y*y);
        if(a>.00001)a*=wakePath(p,w.body.xy,bank,shoreline,echo);
        float2 n=normalize(forward+8.4*y*side);
        wave+=a*float4(n*sin(58.*x),1.08*cos(58.*x),
                       cos(58.*x)*w.axis.z/(58.*length(forward+8.4*y*side)));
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
            float path=wakePath(p,arc.xy,bank,shoreline,echo);
            float k=ray.z*max(.5,1.-2.*(.012+.013*ray.w)*kx);
            wave+=a*packet*path*float4(n*sin(phase),1.42*cos(phase),cos(phase)/k);
        }
    }
    if(echo)wave.xy=reflect(wave.xy,bank.normal);
    return wave;
}
// Jitter displaces a sample by at most sqrt(2)*(.026+.005)/2 metres.
// Reflection preserves its length. Allow a little extra for rounding.
bool nearStep(float2 p,float4 contact,float4 bow){
    const float slack=.023;
    return abs(length(p-contact.xy)-contact.z)<footLimit/heelK+slack ||
           abs(length(p-bow.xy)-bow.z)<footLimit/bowK+slack;
}
#ifdef __METAL_VERSION__
static_assert(AquaSplashes<=32 && AquaSplashes<=AquaWaveCount,"One bit and bow per footfall");
float4 contactSurface(float2 p,AQUA_FRAME f,constant AquaWaves& steps,
                    constant AquaWake *wakes,AQUA_IMAGE shoreline){
#else
float4 contactSurface(float2 p,AQUA_FRAME f,AQUA_IMAGE shoreline){
#endif
    float age=f.eyeTime.w-f.lightUp.z;
    bool tapped=f.lightUp.w>0. && age>=0. && age<1.7;
    float4 touch=0.;
    float4 wake=0.;
    // The three hollows are disjoint. Reject open water and deep swims
    // before looking up the shoreline or evaluating individual strokes.
    int animal=-1;
    for(int i=0;i<AquaSwimWakes;i++){
        float2 delta=p-wakes[i].body.xy;
        if(dot(delta,delta)<wakes[i].body.w)animal=i;
    }
    float2 delta=p-steps.ring.yz;
    bool footfalls=dot(delta,delta)<steps.ring.w;
    if(!footfalls && !tapped && animal<0)return 0.;
    Bank bank=bankAt(shoreline,p);
    float2 n=bank.normal;
    // Evaluate the original expanding wave at the mirror point.
    // Its longer path supplies the delay, even when time is paused.
    float2 image=p-2.*bank.distance*n;
    if(tapped && waterline(shoreline,f.lightUp.xy).x>.002){
        float2 source=f.lightUp.xy;
        if(abs(length(p-source)-.44*age)<.25){
            touch=ring(p-source,age)*transmission(shoreline,p,source,bank.distance);
        }
        float side=bank.distance+dot(source-p,n);
        if(bank.gain>0. && side>0.){
            float4 echo=ring(image-source,age);
            echo.xy=reflect(echo.xy,n);
            touch+=echo*bank.gain*smoothstep(0.,.035,side);
        }
    }
    // Even within the bounding circle most points fall between crests.
    // Test the mirror separately so an echo can outlive the direct wave here.
    uint directMask=0,echoMask=0;
    if(footfalls){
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
            uint i=firstContact(bits);
            float4 contact=steps.splashes[i], bow=steps.trains[i];
            if(directMask&(1u<<i)){
                float4 direct=stepWave(q,contact,bow);
                if(any(direct!=0.))wake+=direct*transmission(shoreline,p,contact.xy,bank.distance);
            }
            if(echoMask&(1u<<i)){
                float side=bank.distance+dot(contact.xy-p,n);
                float4 echo=stepWave(mirrorQ,contact,bow);
                echo.xy=reflect(echo.xy,n);
                wake+=echo*bank.gain*smoothstep(0.,.035,side);
            }
        }
        wake.z*=.68+.46*jitter.x+.26*jitter.y;
    }
    if(animal>=0){
        WAKE_REF w=wakes[animal];
        wake+=swimWave(p,w,bank,shoreline,false);
        if(bank.gain>0.)wake+=swimWave(p,w,bank,shoreline,true);
    }
    return touch+wake;
}
#undef WAKE_REF

#ifdef __METAL_VERSION__
float3 contactWaves(float2 p,AQUA_FRAME f,constant AquaWaves& steps,
                    constant AquaWake *wakes,AQUA_IMAGE shoreline){
    return contactSurface(p,f,steps,wakes,shoreline).xyz;
}
#else
float3 contactWaves(float2 p,AQUA_FRAME f,AQUA_IMAGE shoreline){
    return contactSurface(p,f,shoreline).xyz;
}
#endif
