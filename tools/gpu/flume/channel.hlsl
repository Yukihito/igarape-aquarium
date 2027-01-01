// D2Q9 with f_i - w_i stored for accuracy at small Mach numbers.
// Each dispatch pulls the previous post-collision populations. Lattice units.
#ifndef FIN
cbuffer Run : register(b0) {
    int W, H, D, stepId;
    float speed, omega;
    uint decay, observe;
};
#else
cbuffer Motion : register(b0) {
    int W,H,D,stepId;
    float speed,omega;
    uint first,observe;
    float sine,cosine,heave,vy;
    float spin,enabled;
};
#endif
RWStructuredBuffer<float> src : register(u0);
RWStructuredBuffer<float> dst : register(u1);
#ifndef FIN
RWStructuredBuffer<float4> field : register(u2);
#endif
static const int2 c[9]={int2(0,0),int2(1,0),int2(-1,0),int2(0,1),int2(0,-1),
                         int2(1,1),int2(-1,-1),int2(1,-1),int2(-1,1)};
static const int opposite[9]={0,2,1,4,3,6,5,8,7};
float eq(int k,float dr,float2 u){
    float a=dot(c[k],u);
    float w=(k==0?4./9.:(k<=4?1./9.:1./36.));
    return w*(dr+(1.+dr)*(3.*a+4.5*a*a-1.5*dot(u,u)));
}
float loadF(int2 p,int k){return src[p.x+W*(p.y+H*k)];}

#ifndef FIN
[numthreads(32,8,1)]
void evolve(uint3 id:SV_DispatchThreadID){
    int2 p=id.xy;
    if(p.x>=W || p.y>=H)return;
    int n=p.x+W*p.y;
    float y=(p.y+.5)/H;
    float2 r=float2(p)+.5-2.*D;
    float rr=.25*D*D;
    if(!decay && dot(r,r)<=rr){
        if(observe)field[n]=0.;
        return; // no other cell reads a population inside the disk
    }
    float f[9],dr=0.;
    float2 u=0.,force=0.;
    bool endcap=!decay && (p.x==0 || p.x==W-1);
    if(stepId==0){
        if(decay)u.x=speed*sin(3.141592654*y);
    }else{
        [unroll]for(int k=0;k<9;k++){
            int2 from=p-c[k];
            float2 d=r-c[k];
            float v;
            if(endcap){
                v=loadF(int2(p.x==0?1:W-2,p.y),k);
                // Relax the outlet towards the adjacent state over one
                // advective cell crossing. Do not reflect grid-scale noise
                // straight back into the last fluid column.
                if(p.x==W-1)v=lerp(loadF(p,k),v,speed);
            }else if(from.y<0 || from.y>=H){
                v=loadF(p,opposite[k]); // halfway no slip
            }else if(!decay && dot(d,d)<=rr){
                // Linear interpolated bounce-back at the exact link intersection.
                float a=dot(c[k],c[k]),b=dot(r,c[k]);
                float q=saturate((b-sqrt(max(0.,b*b-a*(dot(r,r)-rr))))/max(1.,a));
                float outF=loadF(p,opposite[k]);
                if(q<.5)v=lerp(loadF(p+c[k],opposite[k]),outF,2.*q);
                else v=lerp(loadF(p,k),outF,.5/q);
                // Rest-state pressure cancels over the closed contour.
                force-=c[k]*(outF+v);
            }else{
                if(from.x<0)from.x=W-1;
                if(from.x>=W)from.x=0;
                v=loadF(from,k);
            }
            f[k]=v;
            dr+=v;
            u+=v*c[k];
        }
        u/=1.+dr;
    }
    float2 oldU=u;
    float oldR=dr;
    if(endcap){
        // Extrapolate non-equilibrium from the adjacent post-collision cell.
        if(p.x==0)u=float2(6.*speed*y*(1.-y)*smoothstep(0.,8.,stepId*speed/D),0.);
        else dr=0.;
    }
    [unroll]for(int i=0;i<9;i++){
        float fe=eq(i,dr,u);
        float v=fe;
        if(stepId!=0)v=endcap ? fe+(f[i]-eq(i,oldR,oldU)) : lerp(f[i],fe,omega);
        dst[n+W*H*i]=v;
    }
    if(observe)field[n]=float4(u/speed,force);
}
#endif
