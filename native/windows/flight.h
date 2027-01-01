#pragma once
// Observation only. One ordered direct queue, at most three outstanding
// submissions. No separate render targets or histories for future frames.
extern "C" UINT capture_flight_depth(const void *);
extern "C" bool capture_flight_paced(const void *);
extern "C" bool capture_flight_resize(const void *);
extern "C" bool capture_trace(void *, void *, UINT, const AquaFrame *);
extern "C" bool capture_metrics(void *, UINT, double, double, int32_t, bool);

namespace shore {
struct FlightSlot {
    Ref<ID3D12CommandAllocator> alloc;
    Ref<ID3D12GraphicsCommandList> cmd;
    Ref<ID3D12QueryHeap> timers;
    Ref<Resource> model, clocks, contacts, bed, marks;
    UINT64 fence = 0;
    UINT tick = 0, imported = 0, sky = 0, pair = 0, queued = 0;
    bool reused = false;
    double input = 0, encoded = 0, sent = 0, trace = 0, wait = 0, shared = 0;

    template<class T> static void exchange(T &a, T &b) {
        T tmp = a;
        a = b;
        b = tmp;
    }
    // When parked, the slot owns every object the CPU may rewrite.
    void swap(Shore &app) {
        auto &r = app.renderer;
        exchange(alloc.p, r.alloc.p);
        exchange(cmd.p, r.cmd.p);
        exchange(timers.p, r.timers.p);
        exchange(model.p, r.model.p);
        exchange(clocks.p, r.clockData.p);
        exchange(contacts.p, app.wind.contacts.p);
        exchange(bed.p, app.bed.bedFrame.p);
        exchange(marks.p, app.bed.marks.p);
        exchange(fence, r.frameFence);
    }
    UINT64 bytes(Renderer &r) const {
        Resource *buffers[] = {model.p, clocks.p, contacts.p, bed.p, marks.p};
        UINT64 total = 0;
        for (Resource *buffer : buffers) {
            if (!buffer) continue;
            auto desc = buffer->GetDesc();
            total += r.dev->GetResourceAllocationInfo(0, 1, &desc).SizeInBytes;
        }
        return total;
    }
};

struct FlightQueue {
    Shore &app;
    Renderer &r;
    void *rec;
    const UINT depth;
    FlightSlot slots[3];
    UINT issued = 0, retired = 0;
    HANDLE timer = nullptr;
    double origin = now(), deadline = 0, waiting = 0;

    FlightQueue(Shore &scene, void *record)
        : app(scene), r(scene.renderer), rec(record), depth(capture_flight_depth(record)) {
        if (!depth || depth > 3 || app.selection.enabled || app.water.layers || (app.waves.mode && depth != 1))
            fail("flight options", E_INVALIDARG);
        r.requireIdle();
        for (UINT i = 0; i < depth; ++i) {
            if (i) {
                r.createRecording();
                r.buffer(app.wind.contacts, slots[0].contacts->GetDesc().Width, D3D12_HEAP_TYPE_UPLOAD);
                r.buffer(app.bed.bedFrame, slots[0].bed->GetDesc().Width, D3D12_HEAP_TYPE_UPLOAD);
            }
            slots[i].swap(app);
        }
        if (capture_flight_paced(rec)) {
            timer = CreateWaitableTimerExW(nullptr, nullptr, 2, TIMER_ALL_ACCESS);
            if (!timer) timer = CreateWaitableTimerW(nullptr, FALSE, nullptr);
            if (!timer) fail("flight timer", HRESULT_FROM_WIN32(GetLastError()));
        }
    }
    ~FlightQueue() {
        // Even a failed trace or cancelled input must not release in-use slots.
        r.waitFor(r.submitted);
        if (timer) CloseHandle(timer);
    }
    void calibrate() {
        UINT64 gpu, cpu;
        LARGE_INTEGER freq;
        QueryPerformanceFrequency(&freq);
        CHECK(r.queue->GetClockCalibration(&gpu, &cpu));
        app.waves.calibrate(origin);
        printf("sync,%llu,%llu,%.9f\n", gpu, r.hz, double(cpu) / freq.QuadPart - origin);
    }
    void pace() {
        if (!timer) return;
        LARGE_INTEGER due;
        due.QuadPart = -LONGLONG((deadline - now()) * 1e7);
        if (due.QuadPart < 0 && (!SetWaitableTimer(timer, &due, 0, nullptr, nullptr, FALSE) ||
            WaitForSingleObject(timer, 15000) != WAIT_OBJECT_0))
            fail("flight pace", E_FAIL);
        double t = now();
        // Keep a fixed cadence but never repay missed frames after a capture.
        deadline = (t > deadline + 1./60. ? t : deadline) + 1./60.;
    }
    bool retire() {
        auto &slot = slots[retired % depth];
        if (slot.tick != retired || !slot.fence || slot.fence > r.submitted)
            fail("flight retirement order", E_UNEXPECTED);
        double start = now();
        r.waitFor(slot.fence);
        double done = now();
        waiting += done - start;
        slot.swap(app);
        UINT64 times[2];
        double gpu = r.gpuMS(times);
        app.waves.retire(r, slot.tick);
        r.resetRecording();
        slot.swap(app);
        printf("flight,%u,%llu,%u,%.9f,%.9f,%.9f,%.9f,%.9f,%.9f,%llu,%llu,%.9f,%u,%u,%u\n",
               slot.tick, slot.fence, slot.queued, slot.input-origin, slot.encoded-origin,
               slot.sent-origin, slot.trace-origin, slot.wait, slot.shared, times[0], times[1],
               done-origin, slot.imported, slot.sky, slot.pair);
        ++retired;
        return capture_metrics(rec, slot.tick, (slot.encoded-slot.input)*1000., gpu, -1, slot.reused);
    }
    bool drain() {
        while (retired < issued)
            if (!retire()) return false;
        r.requireIdle();
        return true;
    }
    bool resize(UINT w, UINT h) {
        UINT outstanding = issued-retired;
        if (!drain()) return false;
        app.resize(w,h);
        printf("resized,%u,%u,%u,%u\n", issued, w, h, outstanding);
        return true;
    }
    int run(void *state) {
        bool resizing = capture_flight_resize(rec);
        calibrate();
        for (;;) {
            if (resizing) {
                if (issued == 36 && !resize(1537,865)) return 1;
                if (issued == 37 && !resize(1920,1080)) return 1;
                if (issued == 62 && !resize(1537,865)) return 1;
                if (issued == 88 && !resize(3840,2160)) return 1;
            }
            if (issued-retired == depth && !retire()) return 1;
            pace();
            auto &slot = slots[issued % depth];
            slot.input = now();
            const char *png = capture_input(rec, state, issued, float(r.w)/r.h);
            if (!png) break;
            slot.tick = issued;
            slot.wait = waiting;
            waiting = 0;
            slot.queued = issued-retired;
            slot.swap(app);
            r.sharedWait = 0;
            AquaFrame frame;
            if (!app.encode(state, issued ? 1.f/60.f : 0.f, r.targets.result.p, frame)) return 1;
            slot.encoded = now();
            slot.shared = r.sharedWait;
            if (*png) r.copy();
            app.waves.submitPrefix(r);
            r.submit();
            slot.sent = now();
            app.advanceHistory(state);
            slot.imported = r.flow.imported;
            slot.sky = app.accepted.skyEpoch;
            slot.pair = app.lens.readPair;
            slot.reused = app.roadReused;
            slot.swap(app);
            ++issued;
            // Borrowed Rust data are valid only until the next input step.
            if (!capture_trace(rec, state, slot.tick, &frame)) return 1;
            slot.trace = now();
            if (*png) {
                if (!drain()) return 1;
                r.save(png);
            }
        }
        if (!drain()) return 1;
        calibrate();
        UINT64 total = 0;
        for (UINT i = 0; i < depth; ++i) total += slots[i].bytes(r);
        printf("retired,%u,%u,%u,%llu\n", depth, issued, retired, total);
        return fflush(stdout) || ferror(stdout);
    }
};
} // namespace shore

static int flightReplay(Shore &app, void *state, void *rec, const char *path) {
    if (prepareReplay(app, rec, path, 3840, 2160)) return 1;
    shore::FlightQueue frames(app, rec);
    return frames.run(state);
}
