#pragma once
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
struct Cell { float u,v,fx,fy; };

template<class Settings,class Sample=Cell> struct Channel {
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

    void start(int cells, unsigned populations=9) {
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
        constexpr UINT words=sizeof(Settings)/4;
        static_assert(words<=58 && sizeof(Settings)%4==0);
        args[0].Constants={0,0,words};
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
        for(auto& b:fluid)allocate(b,sizeof(float)*UINT64(populations)*cells);
        bytes=sizeof(Sample)*cells;
        allocate(view,bytes);
        allocate(cpu,bytes+16,true);
    }

    double advance(Settings &r,int until,Sample *data){
        OK(allocator->Reset());
        OK(cmd->Reset(allocator.p,kernel.p));
        cmd->SetComputeRootSignature(root.p);
        cmd->SetComputeRootUnorderedAccessView(3,view->GetGPUVirtualAddress());
        cmd->EndQuery(query.p,D3D12_QUERY_TYPE_TIMESTAMP,0);
        const int begin=r.step;
        for(;r.step<=until;r.step++){
            r.observe=r.step==until;
            r.prepare(r.step==begin);
            cmd->SetComputeRoot32BitConstants(0,sizeof(Settings)/4,&r,0);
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
