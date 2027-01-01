#pragma once
#include "shore_formats.h"
#include <math.h>

extern "C" const uint8_t *capture_ray_shader(const void *, size_t *);
extern "C" bool capture_ray_refit(const void *);

namespace shore {
namespace ray_material {
#define AQUA_CONST constexpr
#include "shore-materials.h"
#include "animal-materials.h"
#undef AQUA_CONST
}

// Observation only. The caller retires each submission before the next pose.
// The ordinary street renderer is complete before the first diagnostic marker.
struct RayScene {
    enum Group : UINT { Fixed, Plants, Cards, Animals, Top, Count };
    enum Slot : UINT { Model, Size, Mesh, Faces, Posed, World, Output, Wind, Leaves, Slots };
    static constexpr auto acceleration = D3D12_RESOURCE_STATE_RAYTRACING_ACCELERATION_STRUCTURE;
    static constexpr UINT width = 3840, height = 2160, pixels = width*height, marks = 8;
    struct Tree {
        D3D12_RAYTRACING_GEOMETRY_DESC geometry = {};
        D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_INPUTS input = {};
        Ref<Resource> result;
        UINT first = 0, length = 0;
    } tree[Count];
    Ref<ID3D12Device5> device;
    Ref<ID3D12GraphicsCommandList4> list;
    Ref<ID3D12RootSignature> root;
    Ref<PSO> pose, primary;
    Ref<Resource> positions, faces, instances, scratch, hits, staging, readings;
    Ref<ID3D12QueryHeap> clock;
    UINT64 workspace = 0;
    UINT tick = 0, moving = 0, animals = 0;
    bool refit = false;
    bool active() const { return device.p != nullptr; }
    void programs(Renderer &r, const char *shader, const BYTE *dxil, size_t bytes) {
        D3D12_ROOT_PARAMETER p[Slots] = {};
        p[Model].ParameterType = D3D12_ROOT_PARAMETER_TYPE_CBV;
        p[Size].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        p[Size].Constants = {13, 0, 3};
        for (UINT i = Mesh; i <= World; ++i) {
            p[i].ParameterType = D3D12_ROOT_PARAMETER_TYPE_SRV;
            p[i].Descriptor.ShaderRegister = 100 + i - Mesh;
        }
        p[Output].ParameterType = D3D12_ROOT_PARAMETER_TYPE_UAV;
        D3D12_DESCRIPTOR_RANGE textures[] = {
            {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1, gpu::reg::branches},
            {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 1, gpu::reg::leavesMap}};
        for (UINT i = Wind; i <= Leaves; ++i) {
            p[i].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
            p[i].DescriptorTable = {1, &textures[i-Wind]};
        }
        D3D12_STATIC_SAMPLER_DESC sampler = {};
        sampler.Filter = D3D12_FILTER_MIN_MAG_MIP_LINEAR;
        sampler.AddressU = sampler.AddressV = sampler.AddressW = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
        sampler.MaxLOD = D3D12_FLOAT32_MAX;
        sampler.ShaderRegister = gpu::reg::waterSampler;
        D3D12_ROOT_SIGNATURE_DESC desc = {Slots, p, 1, &sampler};
        Ref<ID3DBlob> code;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, code.put(), nullptr));
        CHECK(device->CreateRootSignature(0, code->GetBufferPointer(), code->GetBufferSize(),
                                          IID_PPV_ARGS(root.put())));
        D3D12_COMPUTE_PIPELINE_STATE_DESC pipeline = {};
        pipeline.pRootSignature = root.p;
        pipeline.CS = {dxil, bytes};
        CHECK(device->CreateComputePipelineState(&pipeline, IID_PPV_ARGS(primary.put())));
        // Compile deformation against the very same source and uniforms as the vertex passes.
        static const char entry[] = R"(
StructuredBuffer<AquaVertex> sourceVertices : register(t100);
StructuredBuffer<uint> movingIds : register(t101);
RWStructuredBuffer<float3> posedVertices : register(u0);
cbuffer PoseRange : register(b13) { uint movingCount, animalStart, idStart; }
[numthreads(64,1,1)]
void updateRayMesh(uint lane:SV_DispatchThreadID) {
    if(lane>=movingCount)return;
    uint i=movingIds[idStart+lane];
    AquaVertex a=sourceVertices[i];
    if(lane>=animalStart) posedVertices[i]=deform(a).world;
    else posedVertices[i]=street(a).world;
}
)";
        size_t n = strlen(shader);
        char *source = (char *)malloc(n + sizeof(entry));
        if (!source) fail("ray shader", E_OUTOFMEMORY);
        memcpy(source, shader, n);
        memcpy(source+n, entry, sizeof(entry));
        r.computePipeline(source, root.p, pose, "updateRayMesh");
        free(source);
    }
    void account(const char *name, Resource *obj) {
        auto d = obj->GetDesc();
        printf("memory,%s,%llu,%llu\n", name, d.Width, device->GetResourceAllocationInfo(0,1,&d).SizeInBytes);
    }
    void buffer(Renderer &r, Ref<Resource> &obj, UINT64 bytes, const char *name, State initial = write) {
        D3D12_RESOURCE_DESC d = {D3D12_RESOURCE_DIMENSION_BUFFER,0,bytes,1,1,1,DXGI_FORMAT_UNKNOWN,
                                 {1,0},D3D12_TEXTURE_LAYOUT_ROW_MAJOR,D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS};
        r.create(obj, d, D3D12_HEAP_TYPE_DEFAULT, initial);
        account(name, obj.p);
    }
    void allocate(Renderer &r, UINT i, const char *name) {
        auto &b = tree[i];
        b.input.Flags = i == Fixed ? D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_TRACE
                                   : D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PREFER_FAST_BUILD;
        if (i != Fixed && refit)
            b.input.Flags |= D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_ALLOW_UPDATE;
        D3D12_RAYTRACING_ACCELERATION_STRUCTURE_PREBUILD_INFO info = {};
        device->GetRaytracingAccelerationStructurePrebuildInfo(&b.input, &info);
        if (!info.ResultDataMaxSizeInBytes) fail("empty ray structure", E_FAIL);
        buffer(r, b.result, info.ResultDataMaxSizeInBytes, name, acceleration);
        if (workspace < info.ScratchDataSizeInBytes) workspace = info.ScratchDataSizeInBytes;
        if (workspace < info.UpdateScratchDataSizeInBytes) workspace = info.UpdateScratchDataSizeInBytes;
        printf("tree,%s,%u,%llu,%llu\n",name,b.length/3,info.ScratchDataSizeInBytes,info.UpdateScratchDataSizeInBytes);
    }
    void start(Renderer &r, const void *rec, const char *shader, const AquaVertex *v, UINT n,
               const uint32_t *ix, const AquaShoreRanges &ranges) {
        size_t bytes;
        auto dxil = capture_ray_shader(rec, &bytes);
        if (!bytes) return;
        refit = capture_ray_refit(rec);
        D3D12_FEATURE_DATA_D3D12_OPTIONS5 caps = {};
        D3D12_FEATURE_DATA_SHADER_MODEL sm = {D3D_SHADER_MODEL_6_5};
        CHECK(r.dev->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5, &caps, sizeof(caps)));
        CHECK(r.dev->CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, &sm, sizeof(sm)));
        printf("dxr,%u,%u,%u\n", UINT(caps.RaytracingTier),UINT(sm.HighestShaderModel),UINT(refit));
        if (caps.RaytracingTier < D3D12_RAYTRACING_TIER_1_1 || sm.HighestShaderModel < D3D_SHADER_MODEL_6_5)
            fail("DXR 1.1 / SM 6.5 required", E_FAIL);
        CHECK(r.dev->QueryInterface(IID_PPV_ARGS(device.put())));
        CHECK(r.cmd->QueryInterface(IID_PPV_ARGS(list.put())));
        programs(r, shader, dxil, bytes);
        static_assert(sizeof(AquaVertex)==64);
        if (r.end/3 >= 1u<<24 || n > 65535*64 || (UINT64(r.end)+n)*4 > UINT_MAX)
            fail("ray mesh too large", E_INVALIDARG);
        // Stable groups, including off-camera geometry. Append unique vertex IDs for animation.
        auto group = [&](UINT k) {
            if (k >= ranges.animalsStart) return Animals;
            if (k >= ranges.foliageStart && k < ranges.pavementStart) return Cards;
            return ray_material::shoreWind(v[ix[k]].material) ? Plants : Fixed;
        };
        for (UINT k=0; k<r.end; ++k)
            if (ix[k]>=n) fail("ray vertex index", E_INVALIDARG);
        UINT *data = (UINT *)malloc((r.end+n)*4);
        BYTE *seen = (BYTE *)calloc(n,1);
        if (!data || !seen) fail("ray mesh", E_OUTOFMEMORY);
        UINT cursor = 0;
        for (UINT g=0; g<Top; ++g) {
            if (g==Animals) animals = moving;
            tree[g].first = cursor;
            for (UINT k=0; k<r.end; k+=3) {
                if (group(k)!=g) continue;
                for (UINT j=k; j<k+3; ++j) {
                    UINT id = ix[j];
                    if (group(j)!=g) fail("mixed ray triangle", E_INVALIDARG);
                    data[cursor++] = id;
                    if (g!=Fixed && !seen[id]) {
                        seen[id] = BYTE(g);
                        data[r.end+moving++] = id;
                    }
                    if ((g==Animals) != (seen[id]==Animals)) fail("mixed ray vertex", E_INVALIDARG);
                }
            }
            tree[g].length = cursor - tree[g].first;
            if (!tree[g].length) fail("missing ray geometry", E_INVALIDARG);
        }
        if (cursor!=r.end) fail("ray mesh coverage", E_INVALIDARG);
        r.upload(faces,data,(r.end+moving)*4,read);
        free(seen);
        free(data);
        account("indices",faces.p);
        buffer(r,positions,UINT64(n)*12,"positions");
        D3D12_RAYTRACING_INSTANCE_DESC objects[Top] = {};
        const char *names[] = {"fixed","plants","cards","animals"};
        for (UINT i=0; i<Top; ++i) {
            auto &b = tree[i];
            auto &geom = b.geometry;
            geom.Type = D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES;
            geom.Flags = i==Cards ? D3D12_RAYTRACING_GEOMETRY_FLAG_NONE : D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE;
            auto &t = geom.Triangles;
            t.IndexFormat = DXGI_FORMAT_R32_UINT;
            t.VertexFormat = DXGI_FORMAT_R32G32B32_FLOAT;
            t.IndexCount = b.length;
            t.VertexCount = n;
            t.IndexBuffer = faces->GetGPUVirtualAddress()+4*b.first;
            t.VertexBuffer = i==Fixed ? D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE{r.vertex->GetGPUVirtualAddress(),sizeof(AquaVertex)}
                                      : D3D12_GPU_VIRTUAL_ADDRESS_AND_STRIDE{positions->GetGPUVirtualAddress(),12};
            b.input.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_BOTTOM_LEVEL;
            b.input.NumDescs = 1;
            b.input.pGeometryDescs = &geom;
            allocate(r,i,names[i]);
            auto &item = objects[i];
            item.Transform[0][0]=item.Transform[1][1]=item.Transform[2][2]=1;
            item.InstanceID = b.first/3;
            item.InstanceMask = 255;
            item.AccelerationStructure = b.result->GetGPUVirtualAddress();
        }
        r.upload(instances,objects,sizeof(objects),read);
        account("instances",instances.p);
        auto &top = tree[Top].input;
        top.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL;
        top.NumDescs = Top;
        top.InstanceDescs = instances->GetGPUVirtualAddress();
        allocate(r,Top,"top");
        buffer(r,scratch,workspace,"scratch");
        buffer(r,hits,UINT64(pixels)*8,"hits");
        r.buffer(staging,UINT64(pixels)*8,D3D12_HEAP_TYPE_READBACK);
        r.buffer(readings,marks*8,D3D12_HEAP_TYPE_READBACK);
        account("readback",staging.p);
        account("clock",readings.p);
        D3D12_QUERY_HEAP_DESC desc = {D3D12_QUERY_HEAP_TYPE_TIMESTAMP, marks};
        CHECK(device->CreateQueryHeap(&desc, IID_PPV_ARGS(clock.put())));
    }
    void mark(UINT i) { list->EndQuery(clock.p,D3D12_QUERY_TYPE_TIMESTAMP,i); }
    void barrier(Resource *obj = nullptr) {
        D3D12_RESOURCE_BARRIER u = {};
        u.Type = D3D12_RESOURCE_BARRIER_TYPE_UAV;
        u.UAV.pResource = obj;
        list->ResourceBarrier(1,&u);
    }
    void build(UINT i) {
        auto &b = tree[i];
        D3D12_BUILD_RAYTRACING_ACCELERATION_STRUCTURE_DESC d = {};
        d.Inputs = b.input;
        d.DestAccelerationStructureData = b.result->GetGPUVirtualAddress();
        d.ScratchAccelerationStructureData = scratch->GetGPUVirtualAddress();
        if (tick && refit) {
            d.SourceAccelerationStructureData = d.DestAccelerationStructureData;
            d.Inputs.Flags |= D3D12_RAYTRACING_ACCELERATION_STRUCTURE_BUILD_FLAG_PERFORM_UPDATE;
        }
        list->BuildRaytracingAccelerationStructure(&d,0,nullptr);
        barrier(); // Share scratch sequentially. Publish the BLAS before building the TLAS.
    }
    void trace(Renderer &r, Resource *atlas) {
        if (r.w!=width || r.h!=height) fail("ray frame dimensions", E_INVALIDARG);
        mark(0);
        r.transition(r.vertex.p, D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER, read);
        if (!tick) build(Fixed);
        mark(1);
        if (tick) r.transition(positions.p, read, write);
        list->SetComputeRootSignature(root.p);
        list->SetComputeRootConstantBufferView(Model,r.model->GetGPUVirtualAddress());
        list->SetComputeRootShaderResourceView(Mesh,r.vertex->GetGPUVirtualAddress());
        list->SetComputeRootShaderResourceView(Faces,faces->GetGPUVirtualAddress());
        list->SetComputeRootUnorderedAccessView(Output,positions->GetGPUVirtualAddress());
        r.bind(Wind,gpu::view::branches);
        UINT params[] = {moving,animals,r.end};
        list->SetComputeRoot32BitConstants(Size,3,params,0);
        list->SetPipelineState(pose.p);
        list->Dispatch((moving+63)/64,1,1);
        r.transition(positions.p,write,read);
        mark(2);
        for (UINT i=Plants; i<=Top; ++i) {
            build(i);
            mark(i+2);
        }
        r.transition(atlas,sample,read);
        r.bind(Leaves,gpu::view::leavesMap);
        UINT size[] = {width,height,0};
        list->SetComputeRoot32BitConstants(Size,3,size,0);
        list->SetComputeRootShaderResourceView(Posed,positions->GetGPUVirtualAddress());
        list->SetComputeRootShaderResourceView(World,tree[Top].result->GetGPUVirtualAddress());
        list->SetComputeRootUnorderedAccessView(Output,hits->GetGPUVirtualAddress());
        list->SetPipelineState(primary.p);
        list->Dispatch(width/8,height/8,1);
        barrier(hits.p);
        r.transition(atlas,read,sample);
        r.transition(r.vertex.p,read,D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER);
        mark(7);
        list->ResolveQueryData(clock.p,D3D12_QUERY_TYPE_TIMESTAMP,0,marks,readings.p,0);
    }
    void collect(Renderer &r) {
        auto time = (const UINT64 *)r.map(readings.p,true);
        auto raster = (const UINT64 *)r.map(r.clockData.p,true);
        if (time[0]<raster[r.timeCount-1]) fail("ray prelude order", E_FAIL);
        printf("span,%u,%.6f,%.6f\n",tick,1000.*(time[marks-1]-raster[0])/r.hz,
               1000.*(time[0]-raster[r.timeCount-1])/r.hz);
        r.clockData->Unmap(0,nullptr);
        printf("ray,%u",tick++);
        for (UINT i=1;i<marks;++i) {
            if (time[i]<time[i-1]) fail("ray query order", E_FAIL);
            printf(",%.6f",1000.*(time[i]-time[i-1])/r.hz);
        }
        putchar('\n');
        readings->Unmap(0,nullptr);
    }
    void save(Renderer &r, const char *path);
};
} // namespace shore
#include "ray_image.h"
