#include "channel.h"
struct Run {
    int w,h,d,step;
    float speed,omega;
    UINT decay,observe;
    void prepare(bool) {}
};
static_assert(sizeof(Run)==32);
// Each saved texel is the area average of the same 1/20 D square.
static void snapshot(FILE *fp,Run r,Cell *v){
    int s=r.d/20;
    for(int y=0;y<r.h;y+=s)for(int x=0;x<r.w;x+=s){
        double a=0,b=0;
        for(int j=0;j<s;j++)for(int i=0;i<s;i++){
            Cell c=v[x+i+r.w*(y+j)];
            a+=c.u; b+=c.v;
        }
        int16_t uv[]={(int16_t)lround(8192*a/(s*s)),(int16_t)lround(8192*b/(s*s))};
        if(fwrite(uv,2,2,fp)!=2)exit(1);
    }
}

int main(int argc,char **argv){
    if(argc!=6)return 2;
    int d=atoi(argv[2]),rate=atoi(argv[3]),re=atoi(argv[4]),movie=atoi(argv[5]);
    if((d!=20&&d!=40&&d!=60)||(rate!=25&&rate!=50)||(re!=100&&re!=20&&re!=0))return 2;
    const bool decay=re==0;
    const int w=decay?32:22*d,h=decay?d:41*d/10;
    double speed=1./rate,nu=speed*d/(decay?100:re);
    Run r={w,h,d,0,float(speed),float(1./(.5+3.*nu)),decay,0};
    Channel<Run> gpu;
    gpu.start(w*h);
    Cell *v=(Cell*)malloc(w*h*sizeof(Cell));
    if(!v)return 1;
    FILE *csv=output(argv[1],"csv");
    FILE *bin=movie&&!decay?output(argv[1],"uv"):nullptr;
    fprintf(csv,"tick,t,d,rate,re,cd,cl,flux_in,flux_out,peak,rel_l2,gpu_ms\n");
    int end=decay?100:1400;
    for(int sample=0;sample<=end;sample++){
        const int tick=sample*d*rate/10;
        const double t=sample*.1;
        double ms=gpu.advance(r,tick,v);
        double drag=0,lift=0,peak=0,in=0,out=0,err=0,norm=0;
        for(int y=0;y<h;y++){
            in+=v[w*y].u/h;
            out+=v[w*y+w-1].u/h;
            constexpr double pi=3.141592653589793;
            double exact=sin(pi*(y+.5)/h)*exp(-pi*pi*t/100.);
            for(int x=0;x<w;x++){
                auto c=v[w*y+x];
                if(!(fabs(c.u)<3.99&&fabs(c.v)<3.99&&isfinite(c.fx)&&isfinite(c.fy))){
                    fprintf(stderr,"invalid flow at step %d (%d,%d)\n",tick,x,y);
                    return 1;
                }
                drag+=c.fx; lift+=c.fy;
                peak=fmax(peak,c.u*c.u+c.v*c.v);
                if(decay){err+=(c.u-exact)*(c.u-exact)+c.v*c.v;norm+=exact*exact;}
            }
        }
        const double scale=2./(speed*speed*d);
        fprintf(csv,"%d,%.1f,%d,%d,%d,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.8g\n",
                tick,t,d,rate,re,drag*scale,lift*scale,in,out,sqrt(peak),decay?sqrt(err/norm):0.,ms);
        if(bin&&sample>=end-160)snapshot(bin,r,v);
        if(sample%400==0)printf("%s t=%g cd=%.5f cl=%.5f\n",argv[1],t,drag*scale,lift*scale);
    }
    free(v);
    return fclose(csv)||(bin&&fclose(bin));
}
