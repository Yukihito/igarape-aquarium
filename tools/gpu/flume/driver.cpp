// Isolated D3D12 compute experiment. No window or renderer resources.
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <d3d12.h>
#include <d3dcompiler.h>
#include <dxgi1_4.h>
#include <stdio.h>
#include <stdlib.h>
#include <math.h>
#include <stdint.h>
#include <string.h>

#define OK(op) do { HRESULT hr_=(op); if(FAILED(hr_)){fprintf(stderr,"%s failed %lx\n",#op,(long)hr_); exit(1);} } while(0)
template<typename T> struct Object {
    T *p = nullptr;
    T *operator->(){return p;}
    ~Object(){if(p)p->Release();}
    Object()=default;
    Object(const Object&)=delete;
    Object& operator=(const Object&)=delete;
};
struct Run {
    int w,h,d,step;
    float speed,omega;
    UINT decay,observe;
};
static_assert(sizeof(Run)==32);
struct Cell { float u,v,fx,fy; };

struct Channel {
    Object<ID3D12Device> dev;
    Object<ID3D12CommandQueue> queue;
    Object<ID3D12CommandAllocator> allocator;
    Object<ID3D12GraphicsCommandList> cmd;
    Object<ID3D12RootSignature> root;
    Object<ID3D12PipelineState> kernel;
    Object<ID3D12Fence> fence;
    Object<ID3D12QueryHeap> query;
    Object<ID3D12Resource> fluid[2],view,cpu;
    UINT64 serial=0,hz=0,bytes=0;
    HANDLE event=nullptr;
    ~Channel(){if(event)CloseHandle(event);}

    void allocate(Object<ID3D12Resource>& b, UINT64 size, bool read=false) {
        D3D12_HEAP_PROPERTIES props={};
        props.Type=read?D3D12_HEAP_TYPE_READBACK:D3D12_HEAP_TYPE_DEFAULT;
        D3D12_RESOURCE_DESC desc={};
        desc.Dimension=D3D12_RESOURCE_DIMENSION_BUFFER;
        desc.Width=size;
        desc.Height=desc.DepthOrArraySize=desc.MipLevels=desc.SampleDesc.Count=1;
        desc.Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR;
        if(!read)desc.Flags=D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        OK(dev->CreateCommittedResource(&props,D3D12_HEAP_FLAG_NONE,&desc,
            read?D3D12_RESOURCE_STATE_COPY_DEST:D3D12_RESOURCE_STATE_UNORDERED_ACCESS,nullptr,IID_PPV_ARGS(&b.p)));
    }

    void start(int cells) {
        Object<IDXGIFactory1> factory;
        OK(CreateDXGIFactory1(IID_PPV_ARGS(&factory.p)));
        for(UINT i=0;;++i){
            Object<IDXGIAdapter1> adapter;
            OK(factory->EnumAdapters1(i,&adapter.p));
            DXGI_ADAPTER_DESC1 info={};
            OK(adapter->GetDesc1(&info));
            if(!wcsstr(info.Description,L"RTX 4070 Ti SUPER"))continue;
            OK(D3D12CreateDevice(adapter.p,D3D_FEATURE_LEVEL_11_0,IID_PPV_ARGS(&dev.p)));
            printf("D3D12 / %ls\n",info.Description);
            break;
        }
        D3D12_COMMAND_QUEUE_DESC q={};
        OK(dev->CreateCommandQueue(&q,IID_PPV_ARGS(&queue.p)));
        OK(queue->GetTimestampFrequency(&hz));
        OK(dev->CreateCommandAllocator(q.Type,IID_PPV_ARGS(&allocator.p)));
        OK(dev->CreateCommandList(0,q.Type,allocator.p,nullptr,IID_PPV_ARGS(&cmd.p)));
        OK(cmd->Close());
        OK(dev->CreateFence(0,D3D12_FENCE_FLAG_NONE,IID_PPV_ARGS(&fence.p)));
        event=CreateEventW(nullptr,FALSE,FALSE,nullptr);
        if(!event)exit(1);
        D3D12_QUERY_HEAP_DESC qt={D3D12_QUERY_HEAP_TYPE_TIMESTAMP,2,0};
        OK(dev->CreateQueryHeap(&qt,IID_PPV_ARGS(&query.p)));
        D3D12_ROOT_PARAMETER args[4]={};
        args[0].ParameterType=D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        args[0].Constants={0,0,8};
        for(UINT i=1;i<=3;i++){
            args[i].ParameterType=D3D12_ROOT_PARAMETER_TYPE_UAV;
            args[i].Descriptor.ShaderRegister=i-1;
        }
        D3D12_ROOT_SIGNATURE_DESC rs={4,args};
        Object<ID3DBlob> sig,cs,err;
        OK(D3D12SerializeRootSignature(&rs,D3D_ROOT_SIGNATURE_VERSION_1,&sig.p,nullptr));
        OK(dev->CreateRootSignature(0,sig->GetBufferPointer(),sig->GetBufferSize(),IID_PPV_ARGS(&root.p)));
        HRESULT hr=D3DCompileFromFile(L"channel.hlsl",nullptr,nullptr,"evolve","cs_5_0",
                                      D3DCOMPILE_OPTIMIZATION_LEVEL3,0,&cs.p,&err.p);
        if(err.p)fprintf(stderr,"%s\n",(char*)err->GetBufferPointer());
        OK(hr);
        D3D12_COMPUTE_PIPELINE_STATE_DESC desc={};
        desc.pRootSignature=root.p;
        desc.CS={cs->GetBufferPointer(),cs->GetBufferSize()};
        OK(dev->CreateComputePipelineState(&desc,IID_PPV_ARGS(&kernel.p)));
        for(auto& b:fluid)allocate(b,36ull*cells);
        bytes=sizeof(Cell)*cells;
        allocate(view,bytes);
        allocate(cpu,bytes+16,true);
    }

    double advance(Run &r,int until,Cell *data){
        OK(allocator->Reset());
        OK(cmd->Reset(allocator.p,kernel.p));
        cmd->SetComputeRootSignature(root.p);
        cmd->SetComputeRootUnorderedAccessView(3,view->GetGPUVirtualAddress());
        cmd->EndQuery(query.p,D3D12_QUERY_TYPE_TIMESTAMP,0);
        for(;r.step<=until;r.step++){
            r.observe=r.step==until;
            cmd->SetComputeRoot32BitConstants(0,8,&r,0);
            for(int i=0;i<2;++i)
                cmd->SetComputeRootUnorderedAccessView(i+1,fluid[(r.step+i)&1]->GetGPUVirtualAddress());
            cmd->Dispatch((r.w+31)/32,(r.h+7)/8,1);
            D3D12_RESOURCE_BARRIER b={};
            b.Type=D3D12_RESOURCE_BARRIER_TYPE_UAV;
            cmd->ResourceBarrier(1,&b);
        }
        cmd->EndQuery(query.p,D3D12_QUERY_TYPE_TIMESTAMP,1);
        cmd->ResolveQueryData(query.p,D3D12_QUERY_TYPE_TIMESTAMP,0,2,cpu.p,bytes);
        D3D12_RESOURCE_BARRIER b={};
        b.Transition={view.p,0,D3D12_RESOURCE_STATE_UNORDERED_ACCESS,D3D12_RESOURCE_STATE_COPY_SOURCE};
        cmd->ResourceBarrier(1,&b);
        cmd->CopyBufferRegion(cpu.p,0,view.p,0,bytes);
        b.Transition={view.p,0,D3D12_RESOURCE_STATE_COPY_SOURCE,D3D12_RESOURCE_STATE_UNORDERED_ACCESS};
        cmd->ResourceBarrier(1,&b);
        OK(cmd->Close());
        ID3D12CommandList *lists[]={cmd.p};
        queue->ExecuteCommandLists(1,lists);
        OK(queue->Signal(fence.p,++serial));
        OK(fence->SetEventOnCompletion(serial,event));
        if(WaitForSingleObject(event,30000)!=WAIT_OBJECT_0)exit(1);
        OK(dev->GetDeviceRemovedReason());
        void *ptr=nullptr;
        OK(cpu->Map(0,nullptr,&ptr));
        memcpy(data,ptr,bytes);
        UINT64 time[2];
        memcpy(time,(char*)ptr+bytes,16);
        D3D12_RANGE none={};
        cpu->Unmap(0,&none);
        return 1000.*(time[1]-time[0])/hz;
    }
};

static FILE *output(const char *id,const char *suffix){
    char name[128];
    if(snprintf(name,sizeof(name),"%s.%s",id,suffix)>=(int)sizeof(name))exit(1);
    FILE *fp=fopen(name,"wb");
    if(!fp)exit(1);
    return fp;
}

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
    Channel gpu;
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
