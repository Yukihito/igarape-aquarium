// Appended to channel.hlsl by foil.sh. The fin moves through
// a continuous field, so there are no uninitialised "uncovered" nodes.
struct Record {float2 u; float2 impulse; float work;};
RWStructuredBuffer<Record> records : register(u2);


[numthreads(32,8,1)]
void evolve(uint3 id:SV_DispatchThreadID){
    int2 p=id.xy;
    if(p.x>=W || p.y>=H)return;
    int n=p.x+W*p.y;
    float f[9],dr=0.;
    float2 u=0.;
    bool endcap=p.x==0 || p.x==W-1;
    if(stepId==0)u.x=speed;
    else{
        [unroll]for(int k=0;k<9;k++){
            int2 from=p-c[k];
            float v;
            if(endcap){
                v=loadF(int2(p.x==0?1:W-2,p.y),k);
                if(p.x==W-1)v=lerp(loadF(p,k),v,speed);
            }else if(from.y<0 || from.y>=H){
                // Specular reflection at free-slip walls.
                int mirror=k<=4?opposite[k]:(k<=6?k+2:k-2);
                v=loadF(int2(from.x,p.y),mirror);
            }else v=loadF(from,k);
            f[k]=v;
            dr+=v;
            u+=v*c[k];
        }
        u/=1.+dr;
    }
    float2 oldU=u;
    float oldR=dr;
    float2 r=(float2(p)+.5)/D-float2(3.,3.+heave);
    float2 wall=speed*float2(-spin*r.y,vy+spin*r.x);
    if(endcap){
        if(p.x==0)u=float2(speed,0.);
        else dr=0.;
    }else if(enabled && stepId>0 && dot(r,r)<1.){
        float2 q=float2(dot(r,float2(cosine,sine))-.25,dot(r,float2(-sine,cosine)));
        // F/|grad F| approximates signed distance near the ellipse.
        float2 g=q*float2(4.,156.25);
        float distance=(dot(q,g)-1.)/max(1.e-6,2.*length(g));
        float fraction=1.-smoothstep(-.8,.8,D*distance);
        u=lerp(u,wall,fraction);
    }
    [unroll]for(int i=0;i<9;i++){
        float fe=eq(i,dr,u);
        // Preserve non-equilibrium stress during the velocity correction.
        float v=stepId==0?fe:fe+(endcap?1.:1.-omega)*(f[i]-eq(i,oldR,oldU));
        dst[n+W*H*i]=v;
    }
    // Accumulate every substep, never just a single sample of the force.
    float2 xy=(float2(p)+.5)/D;
    bool nearFin=abs(xy.x-3.)<1.1 && abs(xy.y-3.)<2.;
    if(nearFin || observe){
        Record s=(Record)0;
        if(!first && nearFin)s=records[n];
        if(nearFin){
            float2 dp=(1.+dr)*(u-oldU);
            s.impulse+=dp;
            s.work+=dot(dp,wall);
        }
        if(observe)s.u=u/speed;
        records[n]=s;
    }
}
