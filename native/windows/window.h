// Interaction stays in Rust. Win32 only translates input into the same
// actions and half-height screen coordinates as the AppKit front end.
struct Window {
    void *state;
    bool playing, dirty = true;
    UINT width = 0, height = 0;
    int lastX = 0, lastY = 0;
    float scale() const { return 2.f / (height ? height : 1); }
    void send(UINT id, float x = 0, float y = 0, float z = 0) {
        if (!width || !height)
            return;
        playing = specimen_event(state, id, x, y, z, float(width) / height);
        dirty = true;
    }
    void key(HWND hwnd, WPARAM k, bool repeat) {
        switch (k) {
        case VK_ESCAPE:
            DestroyWindow(hwnd);
            return;
        case VK_OEM_MINUS:
        case VK_SUBTRACT:
            send(13, 0, 0, -.14f);
            return;
        case VK_OEM_PLUS:
        case VK_ADD:
            send(13, 0, 0, .14f);
            return;
        case 'Q':
        case 'E':
            send(11, 0, 0, k == 'Q' ? .06f : -.06f);
            return;
        case VK_OEM_PERIOD:
            send(15);
            return;
        }
        if (repeat)
            return;
        if ('1' <= k && k <= '6')
            send(UINT(k - '0'));
        else
            switch (k) {
            case 'L':
                send(7);
                break;
            case 'B':
                send(8);
                break;
            case VK_SPACE:
                send(9);
                break;
            case 'R':
                send(10);
                break;
            case '7':
                send(16);
                break;
            case '8':
                send(17, float((specimen_species(state) + 1) % 3));
                break;
            case '9':
                send(18);
                break;
            case '0':
                send(19);
                break;
            }
    }
    static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
        if (msg == WM_NCCREATE)
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (LONG_PTR)((CREATESTRUCTW *)lp)->lpCreateParams);
        auto a = (Window *)GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        if (a) {
            int x = GET_X_LPARAM(lp), y = GET_Y_LPARAM(lp);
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
            case WM_KEYDOWN:
                a->key(hwnd, wp, (lp & (1u << 30)) != 0);
                return 0;
            case WM_LBUTTONDBLCLK:
                a->send(14, x * a->scale() - a->width * a->scale() * .5f, 1 - y * a->scale());
                return 0;
            case WM_LBUTTONDOWN:
            case WM_RBUTTONDOWN:
            case WM_MBUTTONDOWN:
                SetCapture(hwnd);
                a->lastX = x;
                a->lastY = y;
                return 0;
            case WM_LBUTTONUP:
            case WM_RBUTTONUP:
            case WM_MBUTTONUP:
                ReleaseCapture();
                return 0;
            case WM_MOUSEWHEEL: {
                POINT p = {x, y};
                ScreenToClient(hwnd, &p);
                a->send(13, (p.x - a->width * .5f) * a->scale(), 1 - p.y * a->scale(),
                        .12f * GET_WHEEL_DELTA_WPARAM(wp) / WHEEL_DELTA);
                return 0;
            }
            case WM_MOUSEMOVE:
                if (GetCapture() == hwnd) {
                    float dx = (x - a->lastX) * a->scale(), dy = (a->lastY - y) * a->scale();
                    if (wp & (MK_RBUTTON | MK_MBUTTON | MK_SHIFT))
                        a->send(12, dx, dy);
                    else if (GetKeyState(VK_MENU) < 0)
                        a->send(11, 0, 0, dx * 2);
                    else
                        a->send(11, dx * 1.65f, dy * 1.65f);
                    a->lastX = x;
                    a->lastY = y;
                }
                return 0;
            }
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    int run(Renderer &r, bool test) {
        SetProcessDPIAware();
        WNDCLASSW c = {};
        c.style = CS_DBLCLKS;
        c.hInstance = GetModuleHandleW(nullptr);
        c.lpfnWndProc = proc;
        c.hCursor = LoadCursorW(nullptr, MAKEINTRESOURCEW(32512));
        c.lpszClassName = L"IgarapeSpecimen";
        if (!RegisterClassW(&c))
            fail("RegisterClass", HRESULT_FROM_WIN32(GetLastError()));
        wchar_t title[640], adapter[512];
        MultiByteToWideChar(CP_UTF8, 0, r.name, -1, adapter, 512);
        swprintf(title, 640,
                 L"標本室    /    %ls    ·    DirectX 12      |      Space  再生・停止     1–6  視点     L  "
                 L"照明     B  背景     8  標本",
                 adapter);
        int w = GetSystemMetrics(SM_CXSCREEN) * 4 / 5, h = GetSystemMetrics(SM_CYSCREEN) * 4 / 5;
        if (w > h * 8 / 5)
            w = h * 8 / 5;
        if (w < 320)
            w = 960;
        RECT rect = {0, 0, w, w * 5 / 8};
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
            dirty = false;
            // SSH has no interactive desktop. Exercise the real HWND messages,
            // camera, resizing and GPU commands against an offscreen target there.
            r.resize(width, height, test ? nullptr : hwnd);
            Ref<Resource> back;
            if (!test)
                CHECK(r.chain->GetBuffer(r.chain->GetCurrentBackBufferIndex(), IID_PPV_ARGS(back.put())));
            double t = now();
            AquaModelDraw draw;
            if (!specimen_frame(state, previous ? float(t - previous) : 0.f, float(width) / height, &draw,
                                sizeof(draw)))
                return 1;
            previous = t;
            r.render(draw, test ? r.result.p : back.p);
            r.submit();
            if (test) {
                dirty = true;
                switch (++frames) {
                case 1:
                    SendMessageW(hwnd, WM_KEYDOWN, '2', 0);
                    break;
                case 2:
                    if (draw.frame.eyeTime[0] != .132f)
                        return 1;
                    SetWindowPos(hwnd, nullptr, 0, 0, 800, 540, SWP_NOMOVE | SWP_NOZORDER);
                    SendMessageW(hwnd, WM_KEYDOWN, '8', 0);
                    break;
                case 3:
                    if (width > 800 || height > 540 || specimen_species(state) != 1)
                        return 1;
                    SendMessageW(hwnd, WM_KEYDOWN, '8', 0);
                    break;
                case 4:
                    if (specimen_species(state) != 2)
                        return 1;
                    SendMessageW(hwnd, WM_KEYDOWN, '9', 0);
                    break;
                case 5:
                    if (!playing || !draw.frame.focus[3])
                        return 1;
                    SendMessageW(hwnd, WM_KEYDOWN, '7', 0);
                    break;
                case 6:
                    if (specimen_species(state) != 0 || !playing)
                        return 1;
                    puts("Win32 input / resize / species (offscreen) OK");
                    DestroyWindow(hwnd);
                }
            } else {
                HRESULT hr = r.chain->Present(1, 0);
                CHECK(hr);
                if (hr == DXGI_STATUS_OCCLUDED)
                    Sleep(100);
            }
        }
    }
};
