#include "channel.h"

// Length c, speed U and time c/U. Pivot a quarter chord from the leading edge.
constexpr double pi=3.141592653589793,area=pi*.5*.08;
constexpr int bins=40,cycles=16;
struct Pose {
    double h,theta,v,w;
    double xdot() const {return -.25*sin(theta)*w;}
    double ydot() const {return v+.25*cos(theta)*w;}
    double kinetic() const {
        return .5*(xdot()*xdot()+ydot()*ydot()+(.25+.08*.08)*.25*w*w);
    }
};
struct Stroke {
    double a,f,alpha;
    int period;
    Pose at(int tick) const {
        double t=double(tick)/period, p=2*pi*t, k=2*pi*f;
        double s=sin(p),c=cos(p),x=fmin(1.,t/3);
        // Quintic startup. Both translation and pitch rates are continuous.
        double m=x*x*x*(10+x*(-15+6*x)), dm=10*f*x*x*(1-x)*(1-x);
        double ddm=(20./3)*f*f*x*(1-x)*(1-2*x);
        double v=a*(m*k*c+dm*s),acc=a*((ddm-m*k*k)*s+2*dm*k*c);
        return {a*m*s,-atan(v)+alpha*m*c,v,-acc/(1+v*v)+alpha*(dm*c-m*k*s)};
    }
};
static Stroke stroke;
struct Motion {
    int w,h,d,step;
    float speed,omega;
    UINT first,observe;
    float sine,cosine,heave,vy,spin,enabled;
    void prepare(bool start){
        first=start;
        Pose p=stroke.at(step);
        sine=float(sin(p.theta)); cosine=float(cos(p.theta));
        heave=float(p.h); vy=float(p.v); spin=float(p.w);
    }
};
struct Record {float u,v,fx,fy,work;};
static_assert(sizeof(Motion)==56 && sizeof(Record)==20);

static void snapshot(FILE *fp,Motion r,Record *data){
    const int s=r.d/20;
    // Display a 10 x 4 window of the 14 x 6 channel.
    int16_t row[400];
    for(int y=r.d;y<5*r.d;y+=s){
        for(int x=r.d;x<11*r.d;x+=s){
            double a=0,b=0;
            for(int j=0;j<s;j++)for(int i=0;i<s;i++){
                auto cell=data[x+i+r.w*(y+j)];
                a+=cell.u; b+=cell.v;
            }
            int i=2*((x-r.d)/s);
            row[i]=(int16_t)lround(4096*a/(s*s));
            row[i+1]=(int16_t)lround(4096*b/(s*s));
        }
        if(fwrite(row,sizeof(row),1,fp)!=1)exit(1);
    }
}
int main(int argc,char **argv){
    if(argc!=8)return 2;
    int d=atoi(argv[2]),rate=atoi(argv[3]),movie=atoi(argv[7]);
    double a=atof(argv[4]),f=atof(argv[5]),alpha=atof(argv[6]);
    if((d!=40&&d!=60)||(rate!=40&&rate!=80)||!(fabs(a)<=.75 && fabs(alpha)<=60)
        || !(f==.25||f==.4||f==.5)||movie<0||movie>2)return 2;
    stroke={a,f,alpha*pi/180.,int(lround(d*rate/f))};
    if(stroke.period%bins)return 2;
    Motion r={14*d,6*d,d,0,1.f/rate,float(1./(.5+3.*d/(150.*rate)))};
    r.enabled=movie==2?0.f:1.f;
    Channel<Motion,Record> gpu;
    gpu.start(r.w*r.h);
    Record *data=(Record*)malloc(r.w*r.h*sizeof(Record));
    if(!data)return 1;
    FILE *csv=output(argv[1],"csv");
    FILE *bin=movie==1?output(argv[1],"uv"):nullptr;
    fprintf(csv,"tick,cycle,d,rate,a,f,alpha,enabled,h,theta,ct,cy,cp,raw_ct,raw_cp,flux_gap,peak,gpu_ms\n");
    int interval=stroke.period/bins;
    for(int i=0;i<=cycles*bins;i++){
        int tick=i*interval;
        double ms=gpu.advance(r,tick,data);
        double fx=0,fy=0,power=0,gap=0,peak=0;
        for(int y=0;y<r.h;y++){
            gap+=(data[r.w*y+r.w-1].u-data[r.w*y].u)/r.h;
            for(int x=0;x<r.w;x++){
                auto c=data[r.w*y+x];
                if(!(fabs(c.u)<7.99&&fabs(c.v)<7.99&&isfinite(c.fx)&&isfinite(c.fy)&&isfinite(c.work))){
                    fprintf(stderr,"invalid %s at %d (%d,%d)\n",argv[1],tick,x,y);
                    return 1;
                }
                fx+=c.fx;fy+=c.fy;power+=c.work;
                peak=fmax(peak,c.u*c.u+c.v*c.v);
            }
        }
        // Force on the fin = -impulse given to water + change of the
        // fictitious fluid momentum inside the ellipse (rigid approximation).
        // For any full cycle these derivative terms telescope to zero.
        Pose p=stroke.at(tick),prev=stroke.at(i?tick-interval:0);
        double scale=2.*rate*rate/(d*interval),mass=2.*area*r.enabled*f*bins;
        double ct=fx*scale-mass*(p.xdot()-prev.xdot());
        double cy=-fy*scale+mass*(p.ydot()-prev.ydot());
        double cp=power*rate*scale-mass*(p.kinetic()-prev.kinetic());
        fprintf(csv,"%d,%.3f,%d,%d,%g,%g,%g,%d,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.9g,%.8g\n",
            tick,double(i)/bins,d,rate,a,f,alpha,int(r.enabled),p.h,p.theta,ct,cy,cp,
            fx*scale,power*rate*scale,gap,sqrt(peak),ms);
        if(bin&&i>=(cycles-2)*bins)snapshot(bin,r,data);
    }
    printf("%s OK\n",argv[1]);
    free(data);
    return fclose(csv)||(bin&&fclose(bin));
}
