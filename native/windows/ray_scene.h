#pragma once
#include "shore_formats.h"
#include <math.h>

extern "C" const uint8_t *capture_ray_shader(const void *, size_t *);
extern "C" bool capture_ray_refit(const void *);

extern "C" const uint8_t *shore_bed_shader(bool vertex, UINT bankVersion, bool solarDisc, size_t *);
extern "C" UINT capture_bank_version(const void *);
extern "C" const uint8_t *shore_mirror_shader(UINT bankVersion, size_t *);
extern "C" bool capture_shore_dxr(const void *);
extern "C" bool capture_water_dxr(const void *);
extern "C" bool capture_refraction(const void *);
extern "C" bool capture_flat_surface(const void *);
extern "C" UINT capture_water_samples(const void *);
extern "C" const uint8_t *capture_water_shader(bool, bool, size_t *);

extern "C" int capture_sun_rays(const void *);
extern "C" int capture_indirect(const void *, UINT *);
extern "C" const uint8_t *capture_road_shader(bool, UINT, size_t *);

namespace shore {
namespace ray_material {
#define AQUA_CONST constexpr
#include "shore-materials.h"
#include "animal-materials.h"
#undef AQUA_CONST
}

// Both the interactive renderer and synchronous replay retire each submission before the next pose.
// Primary diagnostics run after the frame. Water and shadow rays run inside the frame.
struct RayScene {
    enum Group : UINT { Fixed, Plants, Cards, Animals, Top, Count };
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
    UINT samples = 0;
    int sunRays = -1;
    int giFlags = -1;
    UINT giSamples = 0;
    Ref<PSO> detail;
    bool indirect() const { return giFlags >= 0; }
    bool roadRays() const { return sunRays >= 0 || indirect(); }
    bool diagnostic() const { return active() && !samples && !roadRays(); }
    bool refracting = false, flat = false;
    Ref<Resource> reflection, shift;
    bool refit = false;
    bool live = false;
    bool active() const { return device.p != nullptr; }
    static bool supported(Renderer &r) {
        D3D12_FEATURE_DATA_D3D12_OPTIONS5 caps = {};
        D3D12_FEATURE_DATA_SHADER_MODEL sm = {D3D_SHADER_MODEL_6_5};
        return SUCCEEDED(r.dev->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS5, &caps, sizeof(caps))) &&
               caps.RaytracingTier >= D3D12_RAYTRACING_TIER_1_1 &&
               SUCCEEDED(r.dev->CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, &sm, sizeof(sm))) &&
               sm.HighestShaderModel >= D3D_SHADER_MODEL_6_5;
    }
    // Only the final water composite needs a second variant. It runs either
    // directly on the screen or before the depth-of-field pass.
    static void composites(Renderer &r, const char *source) {
        Ref<ID3DBlob> vs, ps;
        D3D12_SHADER_BYTECODE vertex, pixel;
        if (r.shoreDXR) {
            vertex.pShaderBytecode = shore_bed_shader(true, r.bankVersion, r.solarDisc, &vertex.BytecodeLength);
            pixel.pShaderBytecode = shore_mirror_shader(r.bankVersion, &pixel.BytecodeLength);
        } else {
            size_t size = strlen(source) + 32;
            auto variant = static_cast<char *>(malloc(size));
            if (!variant) fail("water composite", E_OUTOFMEMORY);
            snprintf(variant, size, "#define RAY_BED 2\n%s", source);
            compile(variant, "fullScreen", "vs_5_0", vs);
            compile(variant, "water", "ps_5_0", ps);
            free(variant);
            vertex = {vs->GetBufferPointer(), vs->GetBufferSize()};
            pixel = {ps->GetBufferPointer(), ps->GetBufferSize()};
        }
        auto make = [&](DrawPass pass, Ref<PSO> &result) {
            auto d = graphicsDesc(pass, r.samples, r.mirrorSamples);
            d.pRootSignature = r.root.p;
            d.VS = vertex;
            d.PS = pixel;
            CHECK(r.dev->CreateGraphicsPipelineState(&d, IID_PPV_ARGS(result.put())));
        };
        make(PassWater, r.wetScreen);
        make(PassWaterLens, r.wetLens);
    }
    void programs(Renderer &r, const char *shader, const BYTE *dxil, size_t bytes) {
        D3D12_ROOT_PARAMETER p[gpu::ray::count] = {};
        gpu::ray::setup(p);
        D3D12_STATIC_SAMPLER_DESC sampler = {};
        sampler.Filter = D3D12_FILTER_MIN_MAG_MIP_LINEAR;
        sampler.AddressU = sampler.AddressV = sampler.AddressW = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
        sampler.MaxLOD = D3D12_FLOAT32_MAX;
        sampler.ShaderRegister = gpu::reg::waterSampler;
        D3D12_ROOT_SIGNATURE_DESC desc = {gpu::ray::count, p, 1, &sampler};
        Ref<ID3DBlob> code;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, code.put(), nullptr));
        CHECK(device->CreateRootSignature(0, code->GetBufferPointer(), code->GetBufferSize(),
                                          IID_PPV_ARGS(root.put())));
        D3D12_COMPUTE_PIPELINE_STATE_DESC pipeline = {};
        pipeline.pRootSignature = root.p;
        pipeline.CS = {dxil, bytes};
        if (roadRays()) {
            size_t vsLen, liveLen;
            auto vs = capture_road_shader(indirect(),0,&vsLen);
            auto live = capture_road_shader(indirect(),2,&liveLen);
            const DrawPass roads[] = {PassLitRoad,PassLiveRoad};
            for (auto pass : roads) {
                auto d = graphicsDesc(pass, r.samples, r.mirrorSamples);
                d.pRootSignature = r.root.p;
                d.VS = {vs,vsLen};
                d.PS = pass==PassLitRoad ? D3D12_SHADER_BYTECODE{dxil,bytes}
                                         : D3D12_SHADER_BYTECODE{live,liveLen};
                r.graphics[pass].reset();
                CHECK(device->CreateGraphicsPipelineState(&d, IID_PPV_ARGS(r.graphics[pass].put())));
            }
            if (indirect()) {
                size_t animalLen, shellLen, detailLen;
                auto animal = capture_road_shader(true,3,&animalLen);
                auto shell = capture_road_shader(true,4,&shellLen);
                auto surface = capture_road_shader(true,5,&detailLen);
                const DrawPass bodies[] = {PassBody, PassWings};
                for (auto pass : bodies) {
                    auto d = graphicsDesc(pass, r.samples, r.mirrorSamples);
                    d.pRootSignature = r.root.p;
                    d.VS = {animal,animalLen};
                    d.PS = {shell,shellLen};
                    r.graphics[pass].reset();
                    CHECK(device->CreateGraphicsPipelineState(&d,IID_PPV_ARGS(r.graphics[pass].put())));
                }
                // PassWorld is also used before the acceleration structure is ready.
                auto d = graphicsDesc(PassWorld, r.samples, r.mirrorSamples);
                d.pRootSignature = r.root.p;
                d.VS = {vs,vsLen};
                d.PS = {surface,detailLen};
                CHECK(device->CreateGraphicsPipelineState(&d,IID_PPV_ARGS(detail.put())));
            }
        } else if (samples) {
            auto d = graphicsDesc(PassWaterLens, r.samples, r.mirrorSamples);
            d.pRootSignature = r.root.p;
            size_t length;
            auto vs = live ? shore_bed_shader(true, r.bankVersion, r.solarDisc, &length) : capture_water_shader(true, refracting, &length);
            if (refracting && !live) {
                d.NumRenderTargets = 2;
                d.RTVFormats[1] = screen;
            }
            d.VS = {vs, length};
            d.PS = {dxil, bytes};
            CHECK(device->CreateGraphicsPipelineState(&d, IID_PPV_ARGS(primary.put())));
        } else {
            CHECK(device->CreateComputePipelineState(&pipeline, IID_PPV_ARGS(primary.put())));
        }
        // Compile deformation against the very same source and uniforms as the vertex passes.
        static const char entry[] =
#include "pose_rays.inc"
        ;
        size_t n = strlen(shader);
        char *source = (char *)malloc(n + sizeof(entry));
        if (!source) fail("ray shader", E_OUTOFMEMORY);
        memcpy(source, shader, n);
        memcpy(source+n, entry, sizeof(entry));
        r.computePipeline(source, root.p, pose, "updateRayMesh");
        free(source);
    }
    void account(const char *name, Resource *obj) {
        if (live) return;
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
        auto dxil = live ? shore_bed_shader(false, r.bankVersion, r.solarDisc, &bytes) : roadRays() ? capture_road_shader(indirect(),1, &bytes) :
                    samples ? capture_water_shader(false, refracting, &bytes) : capture_ray_shader(rec, &bytes);
        if (!bytes) return;
        refit = roadRays() || samples || capture_ray_refit(rec);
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
        // For reflection only, upward rays leave the surface. Reuse the prefix containing the
        // street and wind-animated plants. No underwater poses or animal BLAS.
        const UINT groups = samples && !refracting ? Animals : Top;
        if (groups==Animals) moving = animals;
        r.upload(faces,data,(r.end+moving)*4,read);
        free(seen);
        free(data);
        account("indices",faces.p);
        buffer(r,positions,UINT64(n)*12,"positions");
        D3D12_RAYTRACING_INSTANCE_DESC objects[Top] = {};
        const char *names[] = {"fixed","plants","cards","animals"};
        for (UINT i=0; i<groups; ++i) {
            auto &b = tree[i];
            auto &geom = b.geometry;
            geom.Type = D3D12_RAYTRACING_GEOMETRY_TYPE_TRIANGLES;
            geom.Flags = (i==Cards || ((refracting || roadRays()) && i==Animals)) ? D3D12_RAYTRACING_GEOMETRY_FLAG_NONE : D3D12_RAYTRACING_GEOMETRY_FLAG_OPAQUE;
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
            item.InstanceMask = indirect() ? (i==Fixed ? 1 : i==Animals ? 2 : 4) : 255;
            // The upward water query ignores submerged animals. The downward one uses all bits.
            if (r.shoreDXR) item.InstanceMask = i==Animals ? 2 : 1;
            item.AccelerationStructure = b.result->GetGPUVirtualAddress();
        }
        r.upload(instances,objects,groups*sizeof(objects[0]),read);
        account("instances",instances.p);
        auto &top = tree[Top].input;
        top.Type = D3D12_RAYTRACING_ACCELERATION_STRUCTURE_TYPE_TOP_LEVEL;
        top.NumDescs = groups;
        top.InstanceDescs = instances->GetGPUVirtualAddress();
        allocate(r,Top,"top");
        buffer(r,scratch,workspace,"scratch");
        // Live refraction follows the window and needs neither a second
        // diagnostic target nor a timestamp readback on every frame.
        if (live) return;
        if (samples) {
            r.image(reflection,width,height,scene,1,D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,sample);
            device->CreateRenderTargetView(reflection.p,nullptr,r.slot(r.rtv.p,gpu::rtv::count));
            device->CreateShaderResourceView(reflection.p,nullptr,r.slot(r.srv.p,gpu::view::count));
            account(refracting ? "refraction" : "reflection",reflection.p);
            if (refracting) {
                r.image(shift,width,height,screen,1,D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,D3D12_RESOURCE_STATE_RENDER_TARGET);
                device->CreateRenderTargetView(shift.p,nullptr,r.slot(r.rtv.p,gpu::rtv::count+1));
                account("shift",shift.p);
            }
        } else if (!roadRays()) {
            buffer(r,hits,UINT64(pixels)*8,"hits");
            r.buffer(staging,UINT64(pixels)*8,D3D12_HEAP_TYPE_READBACK);
            account("readback",staging.p);
        }
        r.buffer(readings,marks*8,D3D12_HEAP_TYPE_READBACK);
        account("clock",readings.p);
        D3D12_QUERY_HEAP_DESC desc = {D3D12_QUERY_HEAP_TYPE_TIMESTAMP, marks};
        CHECK(device->CreateQueryHeap(&desc, IID_PPV_ARGS(clock.put())));
    }
    void resizeWater(Renderer &r) {
        if (!r.tracingWater) {
            reflection.reset();
            return;
        }
        if (reflection.p && reflection->GetDesc().Width == r.w && reflection->GetDesc().Height == r.h)
            return;
        r.requireIdle();
        r.image(reflection,r.w,r.h,scene,1,D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,sample);
        device->CreateRenderTargetView(reflection.p,nullptr,r.slot(r.rtv.p,gpu::rtv::count));
        device->CreateShaderResourceView(reflection.p,nullptr,r.slot(r.srv.p,gpu::view::count));
    }
    void mark(UINT i) { if (!live) list->EndQuery(clock.p,D3D12_QUERY_TYPE_TIMESTAMP,i); }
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
    void waterRays(Renderer &r, Resource *plants) {
        r.transition(plants,read,both);
        r.transition(faces.p,read,both);
        r.transition(r.vertex.p,read,both);
        r.transition(reflection.p,sample,D3D12_RESOURCE_STATE_RENDER_TARGET);
        auto rt = r.slot(r.rtv.p,gpu::rtv::count);
        list->OMSetRenderTargets(shift.p ? 2 : 1,&rt,TRUE,nullptr);
        r.viewport(r.w,r.h);
        bindWorld(r,samples,UINT(flat));
        list->SetPipelineState(primary.p);
        list->DrawInstanced(3,1,0,0);
        r.endTarget();
        r.transition(reflection.p,D3D12_RESOURCE_STATE_RENDER_TARGET,sample);
        // The combined surface pass still needs these three SRVs during photograph().
        if (!r.shoreDXR) finishWater(r, plants);
        // Separate graphics table, unaffected by the meter and bloom dispatches.
        auto view = r.srv->GetGPUDescriptorHandleForHeapStart();
        view.ptr += gpu::view::count * device->GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV);
        list->SetGraphicsRootDescriptorTable(gpu::reflection::mip,view);
    }
    void finishWater(Renderer &r, Resource *plants) {
        r.transition(r.vertex.p,both,D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER);
        r.transition(faces.p,both,read);
        r.transition(plants,both,read);
    }
    void bindWorld(Renderer &r, UINT rays, UINT plane) {
        list->SetGraphicsRootShaderResourceView(gpu::reflection::mesh,r.vertex->GetGPUVirtualAddress());
        list->SetGraphicsRootShaderResourceView(gpu::reflection::faces,faces->GetGPUVirtualAddress());
        list->SetGraphicsRootShaderResourceView(gpu::reflection::world,tree[Top].result->GetGPUVirtualAddress());
        UINT params[] = {rays,plane,0};
        list->SetGraphicsRoot32BitConstants(gpu::reflection::CameraSize,3,params,0);
    }
    void trace(Renderer &r, Resource *field) {
        if (!live && (r.w!=width || r.h!=height)) fail("ray frame dimensions", E_INVALIDARG);
        mark(0);
        r.transition(r.vertex.p, D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER, read);
        if (!tick) build(Fixed);
        mark(1);
        if (tick) r.transition(positions.p, read, write);
        list->SetComputeRootSignature(root.p);
        list->SetComputeRootConstantBufferView(gpu::ray::Model,r.model->GetGPUVirtualAddress());
        list->SetComputeRootShaderResourceView(gpu::ray::mesh,r.vertex->GetGPUVirtualAddress());
        list->SetComputeRootShaderResourceView(gpu::ray::faces,faces->GetGPUVirtualAddress());
        list->SetComputeRootUnorderedAccessView(gpu::ray::hits,positions->GetGPUVirtualAddress());
        r.bind(gpu::ray::windField,gpu::view::branches);
        UINT params[] = {moving,animals,r.end};
        list->SetComputeRoot32BitConstants(gpu::ray::CameraSize,3,params,0);
        list->SetPipelineState(pose.p);
        list->Dispatch((moving+63)/64,1,1);
        r.transition(positions.p,write,read);
        mark(2);
        for (UINT i=Plants; i<=Top; ++i) {
            if (!samples || refracting || i!=Animals) build(i);
            mark(i+2);
        }
        if (roadRays()) {
            r.transition(r.vertex.p,read,roadVertex);
            r.transition(faces.p,read,both);
            if (indirect()) bindWorld(r,giSamples,UINT(giFlags));
            else bindWorld(r,UINT(sunRays),0);
            return; // End after pavement for shadows, after animals for indirect light.
        }
        if (samples) waterRays(r,field);
        else {
            diagnose(r,field);
            r.transition(r.vertex.p,read,D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER);
        }
        resolveClock();
    }
    static constexpr State roadVertex = State(D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER | sample);
    void finishRoad(Renderer &r) {
        r.transition(faces.p,both,read);
        r.transition(r.vertex.p,roadVertex,D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER);
        resolveClock();
    }
    void resolveClock() {
        if (live) return;
        mark(7);
        list->ResolveQueryData(clock.p,D3D12_QUERY_TYPE_TIMESTAMP,0,marks,readings.p,0);
    }
    void diagnose(Renderer &r, Resource *atlas) {
        r.transition(atlas,sample,read);
        r.bind(gpu::ray::leafAtlas,gpu::view::leavesMap);
        UINT size[] = {width,height,0};
        list->SetComputeRoot32BitConstants(gpu::ray::CameraSize,3,size,0);
        list->SetComputeRootShaderResourceView(gpu::ray::posed,positions->GetGPUVirtualAddress());
        list->SetComputeRootShaderResourceView(gpu::ray::world,tree[Top].result->GetGPUVirtualAddress());
        list->SetComputeRootUnorderedAccessView(gpu::ray::hits,hits->GetGPUVirtualAddress());
        list->SetPipelineState(primary.p);
        list->Dispatch(width/8,height/8,1);
        barrier(hits.p);
        r.transition(atlas,read,sample);
    }
    void collect(Renderer &r) {
        if (live) { ++tick; return; }
        auto time = (const UINT64 *)r.map(readings.p,true);
        auto raster = (const UINT64 *)r.map(r.clockData.p,true);
        if (samples || roadRays()) {
            if (time[0]<raster[0] || time[marks-1]>raster[r.timeCount-1]) fail("inline ray order", E_FAIL);
        } else {
            if (time[0]<raster[r.timeCount-1]) fail("ray prelude order", E_FAIL);
            printf("span,%u,%.6f,%.6f\n",tick,1000.*(time[marks-1]-raster[0])/r.hz,
                   1000.*(time[0]-raster[r.timeCount-1])/r.hz);
        }
        r.clockData->Unmap(0,nullptr);
        printf("ray,%u",tick++);
        for (UINT i=1;i<marks;++i) {
            if (time[i]<time[i-1]) fail("ray query order", E_FAIL);
            printf(",%.6f",1000.*(time[i]-time[i-1])/r.hz);
        }
        putchar('\n');
        readings->Unmap(0,nullptr);
    }
    void saveShift(Renderer &r, const char *path);
    void save(Renderer &r, const char *path);
};
} // namespace shore
#include "ray_image.h"
