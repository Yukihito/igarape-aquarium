// Run the normal renderer without a display, readback or image compression.
// One lap is five minutes. Reset the observer, never the animals or weather.
static const char *exercise(void *state, UINT tick) {
    auto send = [state](ShoreAction action, float x = 0, float y = 0) {
        shore_event(state, action, x, y);
    };
    switch (tick) {
    case 0:
        send(ShoreClearControls);
        if (!shore_walking(state))
            send(ShoreWalk);
        send(ShoreReset);
        send(ShoreLook, 147, -102);
        break;
    case 1: send(ShoreKeys, 8); break;
    case 361: send(ShoreKeys, 0); break;
    case 365: send(ShoreLook, 0, 198); break;
    case 376: send(ShoreCrouch); break;
    case 424:
        send(ShoreSwimmer);
        if (shore_walking(state)) {
            send(ShoreWalk);
            send(ShoreSwimmer);
        }
        break;
    case 536: send(ShoreLook, -71, 48); break;
    case 20 * 60: send(ShoreNext); break;
    case 40 * 60: send(ShoreCrawler); break;
    case 55 * 60: send(ShoreNext); break;
    case 70 * 60: send(ShoreSunrise); break;
    case 90 * 60: send(ShoreLook, -535, 737); break;
    case 100 * 60:
    case 115 * 60:
    case 135 * 60: send(ShoreTap); break;
    case 150 * 60: send(ShoreSunbeams); break;
    case 170 * 60:
        send(ShoreSunrise);
        send(ShoreLook, -535, 737);
        break;
    case 280 * 60: send(ShoreAim, 0.42f, 0.26f); break;
    case 282 * 60: send(ShoreClearControls); break;
    case 285 * 60: send(ShoreReset); send(ShoreKeys, 1); break;
    case 297 * 60: send(ShoreKeys, 0); break;
    }
    UINT s = tick / 60;
    return tick < 424 ? "walk" : s < 40 ? "swimmer" : s < 70 ? "crawler" : s < 90 ? "sun"
           : s < 150 ? "water" : s < 170 ? "resize" : s < 280 ? "idle" : "return";
}

static int endurance(Shore &app, void *state, UINT seconds) {
    Renderer &r = app.renderer;
    Ref<IDXGIAdapter3> adapter;
    CHECK(r.factory->EnumAdapterByLuid(r.dev->GetAdapterLuid(), IID_PPV_ARGS(adapter.put())));
    DXGI_QUERY_VIDEO_MEMORY_INFO mem = {};
    HANDLE timer = CreateWaitableTimerExW(nullptr, nullptr, 2 /* high resolution */, TIMER_ALL_ACCESS);
    if (!timer)
        timer = CreateWaitableTimerW(nullptr, FALSE, nullptr);
    if (!timer)
        fail("CreateWaitableTimer", HRESULT_FROM_WIN32(GetLastError()));
    printf("tick,scene,w,h,elapsed_s,gap_ms,resize_ms,cpu_ms,submit_ms,gpu_ms,work_ms,"
           "local_bytes,budget_bytes,reuse,sim_s,walking\n");
    double start = now(), previous = start, deadline = start;
    for (UINT i = 0; i < seconds * 60; ++i) {
        double t = now();
        UINT tick = i % (300 * 60), s = tick / 60;
        const char *scene = exercise(state, tick);
        bool small = s >= 150 && s < 170 && !(s % 2);
        UINT w = small ? (s % 4 ? 1920 : 1537) : 3840;
        UINT h = small ? (s % 4 ? 1080 : 865) : 2160;
        bool changed = w != r.w || h != r.h;
        double begin = now();
        app.resize(w, h);
        double resized = now();
        AquaFrame f;
        if (!app.encode(state, i ? 1.f / 60.f : 0.f, r.targets.result.p, f))
            return 1;
        double encoded = now();
        r.submitAndWait();
        app.accept(state);
        double done = now();
        double gpu = r.gpuMS();
        if (changed || i % 60 == 0)
            CHECK(adapter->QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mem));
        printf("%u,%s,%u,%u,%.6f,%.3f,%.3f,%.3f,%.3f,%.3f,%.3f,%llu,%llu,%d,%.4f,%d\n",
               i, scene, w, h, t - start, (t - previous) * 1000, (resized - begin) * 1000,
               (encoded - resized) * 1000, (done - encoded) * 1000, gpu, (done - t) * 1000,
               mem.CurrentUsage, mem.Budget, int(app.roadReused), f.eyeTime[3], int(shore_walking(state)));
        if (i % 60 == 0 && fflush(stdout))
            return 1;
        previous = t;
        // Avoid a burst of catch-up frames after a slow allocation.
        deadline = fmax(deadline + 1. / 60., done);
        LARGE_INTEGER due;
        due.QuadPart = -LONGLONG((deadline - now()) * 1e7);
        if (due.QuadPart < 0) {
            if (!SetWaitableTimer(timer, &due, 0, nullptr, nullptr, FALSE) ||
                WaitForSingleObject(timer, INFINITE) != WAIT_OBJECT_0)
                fail("Frame timer", HRESULT_FROM_WIN32(GetLastError()));
        }
    }
    CloseHandle(timer);
    return fflush(stdout) || ferror(stdout);
}
