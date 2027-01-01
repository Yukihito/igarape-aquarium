// Fixed inertial lattice. The only momentum source in the tank is the
// moving swimmer. Store f_i - w_i; directions come in opposite pairs.
cbuffer Pose : register(b0) {
    int W, rows, D, stepId;
    int H, Z, first, observe;
    float speed, omega, x0, y0;
    float vx, vy, yaw, turn;
    float phase, lag, strength, rampRate;
    float bias, rudder, brake, brakeRate;
    float phaseRate, tiltSide;
};
struct Record {float3 velocity; float3 impulse; float work; float mask;};
RWStructuredBuffer<float> src:register(u0);
RWStructuredBuffer<float> dst:register(u1);
RWStructuredBuffer<Record> sampleField:register(u2);

static const int3 c[19]={
 int3(0,0,0), int3(1,0,0),int3(-1,0,0),int3(0,1,0),int3(0,-1,0),int3(0,0,1),int3(0,0,-1),
 int3(1,1,0),int3(-1,-1,0),int3(1,-1,0),int3(-1,1,0),
 int3(1,0,1),int3(-1,0,-1),int3(1,0,-1),int3(-1,0,1),
 int3(0,1,1),int3(0,-1,-1),int3(0,1,-1),int3(0,-1,1)
};
float eq(int k,float dr,float3 u){
    float a=dot(c[k],u);
    float w=k==0?1./3.:(k<=6?1./18.:1./36.);
    return w*(dr+(1.+dr)*(3.*a+4.5*a*a-1.5*dot(u,u)));
}

// Dimensions from src/life/lobes.rs and cuticle.rs, in units of one
// station interval (248/12 mm). Join overlapping lobes into a flexible
// sheet. At each station the leading and trailing edges move together
// with their neighbours rather than occupying the same voxels twice.
static const float reach[13]={46,63,78,87,91,90,86,79,69,55,41,31,23};
static const float sweep[13]={12,16,20,24,26,27,27,26,24,21,17,14,11};
static const float widths[13]={26,29,30,31,32,32,31,30,28,24,19,13,10};
float shape(float3 p,out float3 motion){
    motion=0.;
    const float mm=12./248.;
    float ax=p.x+101.*mm;
    float q=clamp(ax,0.,11.999);
    int j=int(q);
    float radius=mm*lerp(widths[j],widths[j+1],frac(q));
    float cap=max(0.,max(-ax*.50,(ax-12.)*1.75));
    float body=(sqrt(dot(float3(cap,p.y/radius,p.z/(.69*radius)),
                         float3(cap,p.y/radius,p.z/(.69*radius))))-1.)*radius;
    // Three pairs plus the shorter central blade, with shared shoulders.
    float2 a=p.xy-float2(7.44,0.);
    float2 local=float2(a.x*cos(rudder)+a.y*sin(rudder),a.y*cos(rudder)-a.x*sin(rudder));
    // Positive / negative tiltSide selects one half of the fan.
    float portion=tiltSide==0?1.:smoothstep(-.15,.5,tiltSide*local.y);
    float pitch=portion*brake;
    float fan=local.x*cos(pitch)+p.z*sin(pitch);
    float z=p.z*cos(pitch)-local.x*sin(pitch);
    float u=saturate(fan/3.);
    float width=.54+1.95*u;
    float crosswise=local.y/width;
    float lip=3.02-.28*pow(abs(crosswise),4.)-.14*cos(6.*3.14159*crosswise);
    float ridge=u*(.22+.45*crosswise*crosswise);
    float tail=max(max(-fan-.35,fan-lip),max(abs(local.y)-width,abs(z-ridge)-.155));
    float dist=min(body,tail);
    if(tail<body)motion=portion*brakeRate*float3(-p.z*cos(rudder),-p.z*sin(rudder),local.x);
    if(ax< -1. || ax>14. || abs(p.y)<.22)return dist;

    float g=saturate((abs(p.y)-radius*.83)/max(.3,mm*lerp(reach[j],reach[j+1],frac(q))-radius*.83));
    float station=ax-g*mm*lerp(sweep[j],sweep[j+1],frac(q));
    float k=clamp(station,0.,11.999);
    int i=int(k);
    float span=mm*lerp(reach[i],reach[i+1],frac(k));
    float base=.83*mm*lerp(widths[i],widths[i+1],frac(k));
    g=saturate((abs(p.y)-base)/max(.25,span-base));
    float extension=max(-station-.48,station-12.48);
    float outside=max(abs(p.y)-span+.066*(1.-cos(6.2831853*k)),base-abs(p.y));
    float amp=1.28*g*(.36+.64*g)*min(1.,span/3.45)*(1.-max(0.,sign(p.y)*bias));
    float t=phase-lag*station;
    float mid=-.24*(1.-g)+amp*strength*sin(t);
    float fin=max(max(outside,extension),abs(p.z-mid)-.155);
    if(fin<dist)motion=float3(0.,0.,amp*(strength*phaseRate*cos(t)+rampRate*sin(t)));
    return min(dist,fin);
}

[numthreads(32,4,1)]
void evolve(uint3 id:SV_DispatchThreadID){
    if(int(id.x)>=W||int(id.y)>=rows)return;
    int n=id.x+W*id.y,plane=W*rows;
    int3 cell=int3(id.x,id.y%H,id.y/H);
    float f[19],dr=0.;
    float3 u=0.;
    if(stepId>0){
        [unroll]for(int i=0;i<19;i++){
            int3 prev=cell-c[i];
            // Closed, stationary, no-slip box.
            int link=n-c[i].x-W*(c[i].y+H*c[i].z)+i*plane;
            if(any(prev<0)||any(prev>=int3(W,H,Z)))link=n+(i==0?0:((i%2)==1?i+1:i-1))*plane;
            float v=src[link];
            f[i]=v;
            dr+=v;
            u+=v*c[i];
        }
        u/=1.+dr;
    }
    float3 old=u;
    float2 r=(float2(cell.xy)+.5)/D-float2(x0,y0);
    float height=(cell.z+.5-.5*Z)/D;
    float mask=0.;
    float3 wall=0.;
    float3 activeMotion=0.;
    if(abs(height)<3.1 && dot(r,r)<144.){
        float2 ex=float2(cos(yaw),sin(yaw));
        float3 p=float3(dot(r,ex),dot(r,float2(-ex.y,ex.x)),height);
        [branch]if(p.x> -7.4&&p.x<11.5&&abs(p.y)<5.){
            float3 act;
            float gap=shape(p,act);
            mask=1.-smoothstep(-.8,.8,D*gap);
            activeMotion=speed*float3(ex*act.x+float2(-ex.y,ex.x)*act.y,act.z);
            wall=speed*float3(vx-turn*r.y,vy+turn*r.x,0.)+activeMotion;
            u=lerp(old,wall,mask);
        }
    }
    [unroll]for(int k=0;k<19;k++){
        float v=stepId==0?0.:eq(k,dr,u)+(1.-omega)*(f[k]-eq(k,dr,old));
        dst[n+plane*k]=v;
    }
    // Keep the full impulse between observations including cells vacated
    // by a moving edge. All observations below use inertial velocities.
    Record s=(Record)0;
    if(!first)s=sampleField[n];
    float3 dp=(1.+dr)*(u-old);
    s.impulse+=dp;
    s.work+=dot(dp,activeMotion);
    if(observe){s.velocity=u/speed;s.mask=mask;}
    sampleField[n]=s;
}
