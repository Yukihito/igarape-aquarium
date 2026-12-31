#pragma once
// Both hosts run one synchronous loop. The hidden test uses the same messages,
// Rust callbacks and D3D passes with an offscreen target instead of Present.
template <class Controls> struct Window : Controls {
    using Controls::dirty;
    using Controls::height;
    using Controls::playing;
    using Controls::state;
    using Controls::width;
    explicit Window(Controls c) : Controls(c) {}
    static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
        if (msg == WM_NCCREATE)
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (LONG_PTR)((CREATESTRUCTW *)lp)->lpCreateParams);
        auto a = (Window *)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if (a) {

            switch (msg) {
            case WM_SIZE:
                a->width = LOWORD(lp);
                a->height = HIWORD(lp);
                a->dirty = true;
                return 0;
            case WM_PAINT:
                ValidateRect(hwnd, nullptr);
                a->dirty = true;
                return 0;
            case WM_ERASEBKGND:
                return 1;
            case WM_DESTROY:
                PostQuitMessage(0);
                return 0;
            default:
                return a->input(hwnd, msg, wp, lp);
            }
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    template <class Scene> int run(Scene &app, bool test, bool trace = false) {
        Renderer &r = app.renderer;
        SetProcessDPIAware();
        WNDCLASSW c = {};
        c.style = CS_DBLCLKS;
        c.hInstance = GetModuleHandleW(nullptr);
        c.lpfnWndProc = proc;
        c.hCursor = LoadCursorW(nullptr, MAKEINTRESOURCEW(32512));
        c.lpszClassName = L"IgarapeViewer";
        if (!RegisterClassW(&c))
            fail("RegisterClass", HRESULT_FROM_WIN32(GetLastError()));
        wchar_t title[640], adapter[512];
        MultiByteToWideChar(CP_UTF8, 0, r.name, -1, adapter, 512);
        swprintf(title, 640, Controls::title, adapter);
        constexpr int x = Controls::ratioW, y = Controls::ratioH;
        int w = GetSystemMetrics(SM_CXSCREEN) * 4 / 5, h = GetSystemMetrics(SM_CYSCREEN) * 4 / 5;
        if (w > h * x / y)
            w = h * x / y;
        if (w < 320)
            w = 960;
        RECT rect = {0, 0, w, w * y / x};
        AdjustWindowRect(&rect, WS_OVERLAPPEDWINDOW, FALSE);
        HWND hwnd = CreateWindowExW(0, c.lpszClassName, title, WS_OVERLAPPEDWINDOW, CW_USEDEFAULT,
                                    CW_USEDEFAULT, rect.right - rect.left, rect.bottom - rect.top, nullptr,
                                    nullptr, c.hInstance, this);
        if (!hwnd)
            fail("CreateWindow", HRESULT_FROM_WIN32(GetLastError()));
        if (!test)
            ShowWindow(hwnd, SW_SHOW);
        RECT client;
        GetClientRect(hwnd, &client);
        width = client.right;
        height = client.bottom;
        if (trace)
            puts("frame,w,h,interval_ms,cpu_ms,submit_ms,gpu_ms,present_ms,status");
        double previous = 0;
        UINT frames = 0;
        for (;;) {
            MSG m;
            while (PeekMessageW(&m, nullptr, 0, 0, PM_REMOVE)) {
                if (m.message == WM_QUIT)
                    return 0;
                TranslateMessage(&m);
                DispatchMessageW(&m);
            }
            if (!width || !height || (!dirty && !playing)) {
                previous = 0;
                WaitMessage();
                continue;
            }
            if (!test)
                this->poll(hwnd);
            dirty = false;
            // SSH has no interactive desktop. Exercise the real HWND messages,
            // camera, resizing and GPU commands against an offscreen target there.
            app.resize(width, height, test ? nullptr : hwnd);
            Ref<Resource> back;
            if (!test)
                CHECK(r.chain->GetBuffer(r.chain->GetCurrentBackBufferIndex(), IID_PPV_ARGS(back.put())));
            double t = now();
            AquaFrame frame;
            float dt = previous ? float(t - previous) : 0;
            if (!app.encode(state, dt, test ? r.targets.result.p : back.p, frame))
                return 1;
            previous = t;
            double encoded = trace ? now() : 0;
            r.submitAndWait();
            app.accept(state);
            double submitted = trace ? now() : 0;
            HRESULT hr = S_OK;
            if (!test) {
                hr = r.chain->Present(1, 0);
                CHECK(hr);
            }
            if (trace) {
                double end = now();
                printf("frame,%u,%u,%.4f,%.4f,%.4f,%.4f,%.4f,%ld\n", width, height, dt * 1000.,
                       (encoded - t) * 1000., (submitted - encoded) * 1000., r.gpuMS(),
                       test ? 0. : (end - submitted) * 1000., hr);
            }
            if (test) {
                dirty = true;
                if (!this->verify(hwnd, ++frames, frame))
                    return 1;
            } else if (hr == DXGI_STATUS_OCCLUDED)
                Sleep(100);
        }
    }
};
