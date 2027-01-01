// Interaction stays in Rust. Win32 only translates input into the same
// actions and half-height screen coordinates as the AppKit front end.
struct SpecimenControls {
    void *state;
    bool playing, dirty = true;
    UINT width = 0, height = 0;
    int lastX = 0, lastY = 0;
    void poll(HWND) {}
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
    static constexpr const wchar_t *title = L"標本室    /    %ls    ·    DirectX 12      |      Space  "
                                            L"再生・停止     1–6  視点     L  照明     B  背景     8  標本";
    void formatTitle(wchar_t (&text)[640], const wchar_t *adapter) const {
        swprintf(text, 640, title, adapter);
    }
    static constexpr int ratioW = 8, ratioH = 5;
    LRESULT input(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {

        int x = GET_X_LPARAM(lp), y = GET_Y_LPARAM(lp);
        switch (msg) {
        case WM_KEYDOWN:
            key(hwnd, wp, (lp & (1u << 30)) != 0);
            return 0;
        case WM_LBUTTONDBLCLK:
            send(14, x * scale() - width * scale() * .5f, 1 - y * scale());
            return 0;
        case WM_LBUTTONDOWN:
        case WM_RBUTTONDOWN:
        case WM_MBUTTONDOWN:
            SetCapture(hwnd);
            lastX = x;
            lastY = y;
            return 0;
        case WM_LBUTTONUP:
        case WM_RBUTTONUP:
        case WM_MBUTTONUP:
            ReleaseCapture();
            return 0;
        case WM_MOUSEWHEEL: {
            POINT p = {x, y};
            ScreenToClient(hwnd, &p);
            send(13, (p.x - width * .5f) * scale(), 1 - p.y * scale(),
                 .12f * GET_WHEEL_DELTA_WPARAM(wp) / WHEEL_DELTA);
            return 0;
        }
        case WM_MOUSEMOVE:
            if (GetCapture() == hwnd) {
                float dx = (x - lastX) * scale(), dy = (lastY - y) * scale();
                if (wp & (MK_RBUTTON | MK_MBUTTON | MK_SHIFT))
                    send(12, dx, dy);
                else if (GetKeyState(VK_MENU) < 0)
                    send(11, 0, 0, dx * 2);
                else
                    send(11, dx * 1.65f, dy * 1.65f);
                lastX = x;
                lastY = y;
            }
            return 0;
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    bool verify(HWND hwnd, UINT frames, const AquaFrame &frame) {
        switch (frames) {
        case 1:
            SendMessageW(hwnd, WM_KEYDOWN, '2', 0);
            break;
        case 2:
            if (frame.eyeTime[0] != .132f)
                return false;
            SetWindowPos(hwnd, nullptr, 0, 0, 800, 540, SWP_NOMOVE | SWP_NOZORDER);
            SendMessageW(hwnd, WM_KEYDOWN, '8', 0);
            break;
        case 3:
            if (width > 800 || height > 540 || specimen_species(state) != 1)
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, '8', 0);
            break;
        case 4:
            if (specimen_species(state) != 2)
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, '9', 0);
            break;
        case 5:
            if (!playing || !frame.focus[3])
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, '7', 0);
            break;
        case 6:
            if (specimen_species(state) != 0 || !playing)
                return false;
            puts("Win32 input / resize / species (offscreen) OK");
            DestroyWindow(hwnd);
        }
        return true;
    }
};
