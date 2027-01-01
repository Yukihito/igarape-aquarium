#include "channel.h"

constexpr double pi=3.141592653589793, frequency=.3;
constexpr int bins=20, beats=9;
constexpr double mass=130., inertia=2850.;
struct Controls {
    int ticks,coast;
    double lag,bias,rudder,brake;
} plan;
struct State {
    double x=35,y=12,angle=0,u=0,v=0,w=0;
    void advance(double dt,double jx,double jy,double torque){
        x+=u*dt;y+=v*dt;angle+=w*dt;
        u+=jx/mass;v+=jy/mass;w+=torque/inertia;
    }
};
static State body;

static double unit(double x){return fmin(1.,fmax(0.,x));}
static double ease(double x){x=unit(x);return x*x*(3.-2.*x);}
static double slope(double x){x=unit(x);return 6.*x*(1.-x);}

struct Motion {
    int w,h,d,step;
    int height,z,first,observe;
    float speed,omega,x0,y0;
    float vx,vy,yaw,turn;
    float phase,lag,strength,rampRate;
    float bias,rudder,brake,brakeRate;
    float phaseRate,tiltSide;
    void prepare(bool start){
        first=start;
        const double beat=double(step)/plan.ticks;
        double t=step?((step-1)%(plan.ticks/bins)+.5)/(plan.ticks*frequency):0;
        x0=float(body.x+t*body.u);y0=float(body.y+t*body.v);
        yaw=float(body.angle+t*body.w);
        vx=float(body.u);vy=float(body.v);turn=float(body.w);
        phase=float(2*pi*beat);
        phaseRate=float(2*pi*frequency);
        lag=float(plan.lag);
        bias=float(plan.bias);
        rudder=float(plan.rudder);
        strength=float(ease(beat)-(plan.coast?ease(beat-5):0));
        rampRate=float(frequency*(slope(beat)-(plan.coast?slope(beat-5):0)));
        brake=float(plan.brake*ease(beat-5));
        brakeRate=float(plan.brake*frequency*slope(beat-5));
    }
};
struct Record {float u,v,w,fx,fy,fz,work,mask;};
static_assert(sizeof(Motion)==104 && sizeof(Record)==32);

static int8_t quant(double v){return (int8_t)lround(fmax(-127.,fmin(127.,32.*v)));}

// A sparse 3D observation volume in swimmer coordinates. Store actual
// water velocity (no subtraction of the rigid-body velocity) in local axes.
static void sample(FILE *fp,const Motion& r,const Record *data){
    double c=cos(body.angle),s=sin(body.angle);
    for(int k=0;k<12;k++)for(int j=0;j<24;j++){
        int8_t row[52*4];
        for(int i=0;i<52;i++){
            double x=-9.75+.5*i,y=-5.75+.5*j;
            double u=r.d*(body.x+c*x-s*y)-.5;
            double v=r.d*(body.y+s*x+c*y)-.5;
            double z=r.d*(1.25+.5*k)-.5;
            int a=int(floor(u)),b=int(floor(v)),d=int(floor(z));
            u-=a;v-=b;z-=d;
            double vx=0,vy=0,vz=0,mask=0;
            for(int h=0;h<8;h++){
                int X=a+(h&1),Y=b+((h>>1)&1),Z=d+(h>>2);
                if(X<0||X>=r.w||Y<0||Y>=r.height)continue;
                auto p=data[X+r.w*(Y+r.height*Z)];
                double weight=(h&1?u:1-u)*(h&2?v:1-v)*(h&4?z:1-z);
                vx+=p.u*weight;vy+=p.v*weight;vz+=p.w*weight;mask+=p.mask*weight;
            }
            row[4*i]=quant(vx*c+vy*s);row[4*i+1]=quant(vy*c-vx*s);
            row[4*i+2]=quant(vz);row[4*i+3]=int8_t(lround(127.*mask));
        }
        if(fwrite(row,sizeof(row),1,fp)!=1)exit(1);
    }
}

int main(int argc,char **argv){
    if(argc!=11)return 2;
    int d=atoi(argv[2]),rate=atoi(argv[3]),save=atoi(argv[10]);
    plan={int(lround(d*rate/frequency)),atoi(argv[7]),atof(argv[4])*pi/180.,
          atof(argv[5]),atof(argv[6])*pi/180.,atof(argv[8])*pi/180.};
    if((d!=4&&d!=6)||(rate!=30&&rate!=45)||fabs(plan.bias)>1||plan.ticks%bins)return 2;
    Motion r={52*d,24*8*d*d,d,0,24*d,8*d};
    r.speed=1.f/rate;
    r.omega=float(1./(.5+3.*d/(rate*25.)));
    int interval=plan.ticks/bins;
    double dt=1./(bins*frequency);
    r.tiltSide=float(atoi(argv[9]));
    Channel<Motion,Record> gpu;
    int count=r.w*r.h;
    gpu.start(count,19);
    Record *data=(Record*)malloc(count*sizeof(Record));
    if(!data)return 1;
    FILE *csv=output(argv[1],"csv");
    FILE *bin=save?output(argv[1],"uv"):nullptr;
    fprintf(csv,"tick,beat,x,y,yaw,u,v,w,forward,thrust,side,moment,power,port,starboard,tail,peak,gpu_ms\n");
    for(int i=0;i<=beats*bins;i++){
        int tick=i*interval;
        double ms=gpu.advance(r,tick,data);
        double fx=0,fy=0,moment=0,work=0,peak=0,port=0,starboard=0,fan=0;
        double c=cos(r.yaw),s=sin(r.yaw);
        for(int n=0;n<count;n++){
            auto p=data[n];
            double a=p.u*p.u+p.v*p.v+p.w*p.w;
            if(!(a<36.)) {fprintf(stderr,"unstable %s at %d cell %d\n",argv[1],tick,n);return 1;}
            peak=fmax(peak,a);
            if(p.fx==0&&p.fy==0&&p.fz==0)continue;
            double x=(n%r.w+.5)/d-r.x0,y=((n/r.w)%r.height+.5)/d-r.y0;
            fx-=p.fx;fy-=p.fy;
            moment+=y*p.fx-x*p.fy;
            work+=p.work;
            double push=c*p.fx+s*p.fy;
            if(c*x+s*y>7.6)fan+=push;
            else if(c*y-s*x>0)starboard+=push;
            else port+=push;
        }
        double gain=double(rate)/(d*d*d);
        double scale=gain/dt;
        if(i)body.advance(dt,gain*fx,gain*fy,gain*moment);
        double forward=-body.u*cos(body.angle)-body.v*sin(body.angle);
        if(!(body.x>11.&&body.x<41.&&fabs(body.y-12.)<7.&&fabs(body.angle)<1.4&&isfinite(work))){
            fprintf(stderr,"bounds %s at %d (%.3f %.3f %.3f)\n",argv[1],tick,body.x,body.y,body.angle);
            return 1;
        }
        fprintf(csv,"%d,%.2f,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g,%.8g\n",
            tick,double(i)/bins,body.x,body.y,body.angle,body.u,body.v,body.w,forward,
            -scale*(fx*c+fy*s),scale*(fy*c-fx*s),scale*moment,scale*work*rate,
            scale*port,scale*starboard,scale*fan,sqrt(peak),ms);
        if(bin)sample(bin,r,data);
        if(i%bins==0)printf("%s %d (%.3f %.3f) angle %.3f speed %.3f peak %.3f\n",
            argv[1],i/bins,body.x,body.y,body.angle*180/pi,forward,sqrt(peak));
    }
    free(data);
    return fclose(csv)||(bin&&fclose(bin));
}
