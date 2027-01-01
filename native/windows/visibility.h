#pragma once
#include "shore_formats.h"

extern "C" uint32_t shore_block_size();
extern "C" bool shore_blocks(const void *, float (*)[8], size_t);

namespace shore {
// One direct queue and a single retired frame. Commands and their counts
// share a UAV, but each material interval owns a disjoint slice.
struct IndirectSelection {
    struct Range { UINT view, start, stop, word; };
    static_assert(sizeof(Range) == 16 && sizeof(D3D12_DRAW_INDEXED_ARGUMENTS) == 20);
    static constexpr UINT jobs = 12;
    Range ranges[jobs] = {};
    UINT stride = 0, bytes = 0, tick = 0;
    bool enabled = false, audit = false, batch = false;
    const uint8_t *dxil = nullptr;
    size_t dxilSize = 0;
    Ref<ID3D12RootSignature> root;
    Ref<PSO> pipeline;
    Ref<ID3D12CommandSignature> signature;
    Ref<Resource> boxes, table, args, snapshot;
    AquaFrame frame = {};

    void programs(Renderer &r, const char *source) {
        D3D12_ROOT_PARAMETER params[gpu::cull::count] = {};
        gpu::cull::setup(params);
        D3D12_ROOT_SIGNATURE_DESC desc = {gpu::cull::count, params};
        Ref<ID3DBlob> code;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, code.put(), nullptr));
        CHECK(r.dev->CreateRootSignature(0, code->GetBufferPointer(), code->GetBufferSize(), IID_PPV_ARGS(root.put())));
        if (dxilSize) {
            D3D12_FEATURE_DATA_SHADER_MODEL model = {D3D_SHADER_MODEL_6_0};
            D3D12_FEATURE_DATA_D3D12_OPTIONS1 caps = {};
            CHECK(r.dev->CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, &model, sizeof(model)));
            CHECK(r.dev->CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS1, &caps, sizeof(caps)));
            printf("wave,%u,%u,%u,%u\n", UINT(model.HighestShaderModel), UINT(caps.WaveOps),
                   caps.WaveLaneCountMin, caps.WaveLaneCountMax);
            if (model.HighestShaderModel < D3D_SHADER_MODEL_6_0 || !caps.WaveOps)
                fail("SM6 wave experiment unsupported", E_FAIL);
            D3D12_COMPUTE_PIPELINE_STATE_DESC pso = {};
            pso.pRootSignature = root.p;
            pso.CS = {dxil, dxilSize};
            CHECK(r.dev->CreateComputePipelineState(&pso, IID_PPV_ARGS(pipeline.put())));
        } else {
            r.computePipeline(source, root.p, pipeline, "chooseDraws");
        }
        D3D12_INDIRECT_ARGUMENT_DESC draw = {};
        draw.Type = D3D12_INDIRECT_ARGUMENT_TYPE_DRAW_INDEXED;
        D3D12_COMMAND_SIGNATURE_DESC commands = {sizeof(D3D12_DRAW_INDEXED_ARGUMENTS), 1, &draw};
        CHECK(r.dev->CreateCommandSignature(&commands, nullptr, IID_PPV_ARGS(signature.put())));
    }

    UINT blocks(const Range &q) const { return (q.stop + stride - 1) / stride - q.start / stride; }
    UINT capacity(const Range &q) const { return (blocks(q) + 1) / 2; }

    void upload(Renderer &r, void *state, const AquaShoreRanges &mesh) {
        stride = shore_block_size();
        if (!stride || stride % 3 || mesh.end != r.end)
            fail("visibility mesh", E_INVALIDARG);
        const UINT count = (r.end + stride - 1) / stride;
        using Box = float[8];
        Box *data = (Box *)malloc(sizeof(Box) * count);
        if (!data || !shore_blocks(state, data, count))
            fail("visibility blocks", E_INVALIDARG);
        r.upload(boxes, data, UINT(sizeof(Box) * count), read);
        free(data);
        const size_t cuts[] = {0, mesh.foliageStart, mesh.pavementStart, mesh.detailsStart,
                               mesh.animalsStart, mesh.translucentStart, mesh.end};
        UINT next = 0, words = 0;
        auto interval = [&](AquaView view, UINT lo, UINT hi) {
            if (next >= jobs || cuts[lo] >= cuts[hi] || cuts[hi] > r.end || cuts[lo]%3 || cuts[hi]%3)
                fail("visibility interval", E_INVALIDARG);
            Range &q = ranges[next++];
            q = {UINT(view), UINT(cuts[lo]), UINT(cuts[hi]), words};
            if (blocks(q) > 4096)
                fail("visibility group capacity", E_INVALIDARG);
            words += 1 + capacity(q) * 5;
        };
        // World pavement also supplies the optional bake on a stationary frame.
        for (UINT i = 0; i < 6; ++i) interval(AquaViewWorld, i, i+1);
        interval(AquaViewMirror, 0, 1);
        interval(AquaViewMirror, 1, 2);
        interval(AquaViewShadow, 0, 1);
        interval(AquaViewShadow, 1, 2);
        interval(AquaViewShadow, 3, 4);
        interval(AquaViewShadow, 4, 6);
        if (next != jobs) fail("visibility job count", E_INVALIDARG);
        Range meta[1 + jobs] = {{stride}};
        memcpy(meta+1, ranges, sizeof(ranges));
        r.upload(table, meta, sizeof(meta), read);
        bytes = words * 4;
        D3D12_RESOURCE_DESC d = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, bytes, 1, 1, 1, DXGI_FORMAT_UNKNOWN,
                                 {1,0}, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS};
        r.create(args, d, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT);
        if (audit) r.buffer(snapshot, bytes, D3D12_HEAP_TYPE_READBACK);
        UINT64 allocated = 0;
        Resource *resources[] = {boxes.p, table.p, args.p};
        for (auto *resource : resources) {
            auto info = resource->GetDesc();
            allocated += r.dev->GetResourceAllocationInfo(0, 1, &info).SizeInBytes;
        }
        printf("selection,%u,%u,%u,%llu\n", stride, count, bytes, allocated);
    }

    void prepare(Renderer &r, const AquaFrame &light) {
        if (audit) frame = light;
        if (r.profileCull) r.cmd->EndQuery(r.timers.p, D3D12_QUERY_TYPE_TIMESTAMP, r.queryCount-2);
        r.transition(args.p, D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT, write);
        r.cmd->SetComputeRootSignature(root.p);
        r.cmd->SetComputeRootConstantBufferView(gpu::cull::Model, r.model->GetGPUVirtualAddress());
        r.cmd->SetComputeRootShaderResourceView(gpu::cull::cullBoxes, boxes->GetGPUVirtualAddress());
        r.cmd->SetComputeRootShaderResourceView(gpu::cull::cullJobs, table->GetGPUVirtualAddress());
        r.cmd->SetComputeRootUnorderedAccessView(gpu::cull::cullArgs, args->GetGPUVirtualAddress());
        r.cmd->SetPipelineState(pipeline.p);
        r.cmd->Dispatch(jobs, 1, 1);
        if (batch) {
            // Amplify a short interval for the timer. Serialize overwrites of
            // the same indirect arguments. Only the final set is consumed.
            D3D12_RESOURCE_BARRIER barrier = {};
            barrier.Type = D3D12_RESOURCE_BARRIER_TYPE_UAV;
            barrier.UAV.pResource = args.p;
            for (UINT i = 1; i < 64; ++i) {
                r.cmd->ResourceBarrier(1, &barrier);
                r.cmd->Dispatch(jobs, 1, 1);
            }
        }
        r.transition(args.p, write, D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT);
        if (r.profileCull) r.cmd->EndQuery(r.timers.p, D3D12_QUERY_TYPE_TIMESTAMP, r.queryCount-1);
    }
    void draw(Renderer &r, AquaView view, size_t start, size_t stop) const {
        for (auto &q : ranges) {
            if (q.view == UINT(view) && q.start == start && q.stop == stop) {
                r.cmd->ExecuteIndirect(signature.p, capacity(q), args.p, 4*(q.word+1), args.p, 4*q.word);
                return;
            }
        }
        fail("unplanned indirect range", E_INVALIDARG);
    }
    void copy(Renderer &r) {
        r.transition(args.p, D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT, D3D12_RESOURCE_STATE_COPY_SOURCE);
        r.cmd->CopyResource(snapshot.p, args.p);
        r.transition(args.p, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_INDIRECT_ARGUMENT);
    }
    // Validation runs only. Compare every argument after retirement and
    // before advancing simulation. Also count off-camera foliage per view.
    void verify(Renderer &r, void *state) {
        const UINT *base = (const UINT *)r.map(snapshot.p, true);
        auto *world = base + ranges[1].word;
        for (UINT i = 0; i < jobs; ++i) {
            const auto &q = ranges[i];
            const UINT *row = base + q.word;
            AquaVisible cpu;
            if (!shore_visible(state, &frame, q.view, q.start, q.stop, &cpu, sizeof(cpu)) ||
                row[0] > capacity(q) || row[0] != cpu.spanCount || (row[0] && !cpu.spans))
                fail("indirect count mismatch", E_FAIL);
            UINT triangles = 0, outside = 0, cursor = 0;
            for (UINT j = 0; j < row[0]; ++j) {
                const UINT *a = row + 1 + 5*j;
                auto span = cpu.spans[j];
                if (a[0] != span[1]-span[0] || a[1]!=1 || a[2]!=span[0] || a[3] || a[4])
                    fail("indirect argument mismatch", E_FAIL);
                triangles += a[0]/3;
                if (i == 7 || i == 9) {
                    outside += a[0]/3;
                    while (cursor < *world) {
                        const UINT *w = world + 1 + 5*cursor;
                        UINT lo = a[2] > w[2] ? a[2] : w[2];
                        UINT hi = a[2]+a[0] < w[2]+w[0] ? a[2]+a[0] : w[2]+w[0];
                        if (lo < hi) outside -= (hi-lo)/3;
                        if (w[2]+w[0] > a[2]+a[0]) break;
                        ++cursor;
                    }
                }
            }
            printf("checked,%u,%u,%u,%u,%u,%u\n", tick, i, (q.stop-q.start)/3, row[0], triangles, outside);
        }
        snapshot->Unmap(0, nullptr);
        ++tick;
    }
};
} // namespace shore
