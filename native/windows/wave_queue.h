#pragma once
#include "ripples.h"

namespace shore {
// Observation only. The caller retires the direct queue after each frame.
// The wait in submitPrefix makes that fence cover both recording lists too.
struct WaveQueue {
    enum Mode : UINT { Off, Baseline, Serial, Overlap };
    Mode mode = Off;
    bool separate() const { return mode == Serial || mode == Overlap; }
    Ref<ID3D12CommandQueue> queue;
    Ref<ID3D12Fence> done;
    UINT64 value = 0, frequency = 0;
    struct List {
        Ref<ID3D12CommandAllocator> alloc;
        Ref<ID3D12GraphicsCommandList> commands;
        void start(Renderer &r, D3D12_COMMAND_LIST_TYPE type) {
            CHECK(r.dev->CreateCommandAllocator(type, IID_PPV_ARGS(alloc.put())));
            CHECK(r.dev->CreateCommandList(0, type, alloc.p, nullptr, IID_PPV_ARGS(commands.put())));
        }
        void swap(Renderer &r) {
            auto *tmp = commands.p;
            commands.p = r.cmd.p;
            r.cmd.p = tmp;
        }
        void send(ID3D12CommandQueue *target) {
            CHECK(commands->Close());
            ID3D12CommandList *lists[] = {commands.p};
            target->ExecuteCommandLists(1, lists);
        }
        void reset() {
            CHECK(alloc->Reset());
            CHECK(commands->Reset(alloc.p, nullptr));
        }
    } prefix, compute;

    struct Clock {
        Ref<ID3D12QueryHeap> timer;
        Ref<Resource> result;
        UINT count = 0;
        void start(Renderer &r, UINT size) {
            count = size;
            D3D12_QUERY_HEAP_DESC desc = {D3D12_QUERY_HEAP_TYPE_TIMESTAMP, count, 0};
            CHECK(r.dev->CreateQueryHeap(&desc, IID_PPV_ARGS(timer.put())));
            r.buffer(result, sizeof(UINT64)*count, D3D12_HEAP_TYPE_READBACK);
        }
        void mark(Renderer &r, UINT i) {
            r.cmd->EndQuery(timer.p, D3D12_QUERY_TYPE_TIMESTAMP, i);
        }
        void resolve(Renderer &r) {
            r.cmd->ResolveQueryData(timer.p, D3D12_QUERY_TYPE_TIMESTAMP, 0, count, result.p, 0);
        }
        void print(Renderer &r) {
            const UINT64 *ticks = (const UINT64 *)r.map(result.p, true);
            for (UINT i = 0; i < count; ++i) printf(",%llu", ticks[i]);
            result->Unmap(0, nullptr);
        }
    } water, graphics;
    void start(Renderer &r, UINT selected) {
        if (selected > Overlap) fail("wave queue mode", E_INVALIDARG);
        mode = Mode(selected);
        if (!mode) return;
        graphics.start(r, 2);
        water.start(r, 3);
        if (!separate()) return;
        D3D12_COMMAND_QUEUE_DESC desc = {};
        desc.Type = D3D12_COMMAND_LIST_TYPE_COMPUTE;
        CHECK(r.dev->CreateCommandQueue(&desc, IID_PPV_ARGS(queue.put())));
        CHECK(queue->GetTimestampFrequency(&frequency));
        CHECK(r.dev->CreateFence(0, D3D12_FENCE_FLAG_NONE, IID_PPV_ARGS(done.put())));
        compute.start(r, desc.Type);
        prefix.start(r, D3D12_COMMAND_LIST_TYPE_DIRECT);
    }
    void calibrate(double origin) {
        if (!separate()) return;
        UINT64 gpu, cpu;
        LARGE_INTEGER qpc;
        QueryPerformanceFrequency(&qpc);
        CHECK(queue->GetClockCalibration(&gpu, &cpu));
        printf("computeClock,%llu,%llu,%.9f\n", gpu, frequency, double(cpu)/qpc.QuadPart-origin);
    }
    void begin(Renderer &r) {
        if (separate()) {
            r.requireIdle();
            prefix.swap(r);
        }
    }
    void update(Renderer &r, Ripples &wind, const Grid &grid, const AquaShoreDraw &draw) {
        wind.setContacts(r, draw);
        if (separate()) {
            compute.swap(r);
            r.cmd->SetDescriptorHeaps(1, &r.srv.p);
        }
        wind.bindGrid(r, grid);
        if (mode) water.mark(r, 0);
        wind.updatePackets(r, separate());
        if (!separate()) wind.updatePlants(r);
        if (mode) water.mark(r, 1);
        wind.updateWaves(r, separate() ? read : sample);
        if (mode) {
            water.mark(r, 2);
            water.resolve(r);
        }
        if (separate()) {
            // Buffers decay to COMMON at the end of an execution. The two
            // textures stay in NON_PIXEL_SHADER_RESOURCE until the join.
            compute.swap(r);
            wind.bindGrid(r, grid);
            wind.updatePlants(r);
        }
    }
    void fields(Renderer &r, Ripples &wind, State from, State to) {
        if (r.flow.waves) {
            r.transition(wind.slope.p, from, to);
            r.transition(wind.curve.p, from, to);
        }
    }
    void join(Renderer &r, Ripples &wind) {
        if (!mode) return;
        graphics.mark(r, 0);
        if (separate()) {
            // Check the logical dependencies as well as the global draw order.
            for (UINT i = 0; i < r.flow.count; ++i) {
                FrameStep step = r.flow.order[i];
                if (step != StepWaves && (stepAccess(&r.flow, step).reads & (WindPackets | WaveField)))
                    fail("wave consumer before queue join", E_UNEXPECTED);
            }
            prefix.swap(r);
        }
        graphics.mark(r, 1);
        graphics.resolve(r);
        if (separate()) {
            r.transition(wind.packets.p, D3D12_RESOURCE_STATE_COMMON, both);
            fields(r, wind, read, sample);
        }
    }
    void submitPrefix(Renderer &r) {
        if (!separate()) return;
        // Identical resources and lists in both modes. Move just this wait.
        compute.send(queue.p);
        CHECK(queue->Signal(done.p, ++value));
        if (mode == Serial) CHECK(r.queue->Wait(done.p, value));
        prefix.send(r.queue.p);
        if (mode == Overlap) CHECK(r.queue->Wait(done.p, value));
    }
    void retire(Renderer &r, UINT tick) {
        if (!mode) return;
        r.requireIdle();
        if (separate()) {
            if (done->GetCompletedValue() != value) fail("unfinished wave grid", E_UNEXPECTED);
            prefix.reset();
            compute.reset();
        }
        printf("queues,%u,%u,%u", tick, UINT(mode), UINT(r.flow.waves));
        water.print(r);
        graphics.print(r);
        putchar('\n');
    }
};
} // namespace shore
