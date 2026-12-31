// Mouse deltas use client coordinates. Recenter only while walking in the
// foreground. A focus change always releases the pointer and held keys.
struct ShoreControls {
    void *state;
    bool walking;
    bool playing = true, dirty = true;
    UINT width = 0, height = 0, held = 0;
    bool locked = false, resumePointer = false, tapPending = false;
    int lastX = 0, lastY = 0;
    float initialHeight = 0;
    static constexpr const wchar_t *title =
        L"浅瀬    /    %ls    ·    DirectX 12       |       F  歩行・鑑賞     WASD  移動     クリック  "
        L"見回す・水面を叩く     C  しゃがむ     1  アノマロカリス     2  三葉虫     Esc  戻る";
    static constexpr int ratioW = 16, ratioH = 9;
    void release(HWND hwnd) {
        tapPending = false;
        if (locked)
            SetCursor(LoadCursorW(nullptr, MAKEINTRESOURCEW(32512)));
        locked = false;
        if (GetCapture() == hwnd)
            ReleaseCapture();
    }
    void clear(HWND hwnd) {
        held = 0;
        release(hwnd);
        shore_event(state, ShoreClearControls, 0, 0);
    }
    void command(HWND hwnd, ShoreAction action) {
        bool fromWalk = shore_can_resume(state);
        bool next = shore_event(state, action, 0, 0);
        if (walking && !next)
            resumePointer = locked && (action == ShoreSwimmer || action == ShoreCrawler);
        if (next != walking || action == ShoreReset)
            clear(hwnd);
        walking = next;
        if (walking && fromWalk && action == ShoreWalk && resumePointer)
            capture(hwnd);
        if (!shore_can_resume(state))
            resumePointer = false;
    }
    void capture(HWND hwnd) {
        if (GetForegroundWindow() != hwnd)
            return;
        SetCapture(hwnd);
        locked = GetCapture() == hwnd;
        if (locked) {
            SetCursor(nullptr);
            center(hwnd);
        }
    }
    void center(HWND hwnd) {
        POINT p = {LONG(width / 2), LONG(height / 2)};
        if (!ClientToScreen(hwnd, &p) || !SetCursorPos(p.x, p.y))
            release(hwnd);
    }
    bool direction(WPARAM k, bool down, bool repeat) {
        const int keys[] = {VK_LEFT, VK_RIGHT, VK_DOWN, VK_UP, 'A', 'D', 'S', 'W'};
        for (UINT i = 0; i < (walking ? 8 : 4); i++) {
            if (k != WPARAM(keys[i]))
                continue;
            if (down && repeat)
                return true;
            if (down)
                held |= 1u << i;
            else
                held &= ~(1u << i);
            shore_event(state, ShoreKeys, float((held | (held >> 4)) & 15), 0);
            return true;
        }
        return false;
    }
    LRESULT input(HWND hwnd, UINT msg, WPARAM wp, LPARAM lp) {
        int x = GET_X_LPARAM(lp), y = GET_Y_LPARAM(lp);
        switch (msg) {
        case WM_KILLFOCUS:
        case WM_CANCELMODE:
        case WM_ENTERSIZEMOVE:
            resumePointer = false;
            clear(hwnd);
            return 0;
        case WM_CAPTURECHANGED:
            tapPending = false;
            if (locked)
                release(hwnd);
            return 0;
        case WM_SETCURSOR:
            if (locked) {
                SetCursor(nullptr);
                return TRUE;
            }
            break;
        case WM_KEYDOWN:
        case WM_KEYUP: {
            bool repeat = (lp & (1u << 30)) != 0;
            if (direction(wp, msg == WM_KEYDOWN, repeat) || msg == WM_KEYUP || repeat)
                return 0;
            switch (wp) {
            case VK_ESCAPE:
                command(hwnd, walking || shore_can_resume(state) ? ShoreWalk : ShoreReset);
                break;
            case '1':
                command(hwnd, ShoreSwimmer);
                break;
            case '2':
                command(hwnd, ShoreCrawler);
                break;
            case VK_OEM_4:
                command(hwnd, ShorePrevious);
                break;
            case VK_OEM_6:
                command(hwnd, ShoreNext);
                break;
            case 'F':
                command(hwnd, ShoreWalk);
                break;
            case 'R':
                command(hwnd, ShoreReset);
                break;
            case 'C':
                command(hwnd, ShoreCrouch);
                break;
            case VK_SPACE:
                command(hwnd, ShorePause);
                break;
            case '3':
                command(hwnd, ShoreOverview);
                break;
            case '4':
                command(hwnd, ShoreStreet);
                break;
            case '5':
                command(hwnd, ShoreSunrise);
                break;
            case '7':
                command(hwnd, ShorePole);
                break;
            case '8':
                command(hwnd, ShoreBend);
                break;
            case '9':
                command(hwnd, ShoreVerge);
                break;
            }
            return 0;
        }
        case WM_LBUTTONDOWN:
        case WM_LBUTTONDBLCLK:
        case WM_RBUTTONDOWN:
            // The first click only locks the walking camera. Subsequent
            // clicks hit its centre. In orbit use the released cursor.
            tapPending = msg != WM_RBUTTONDOWN && (!walking || locked);
            if (walking && msg != WM_RBUTTONDOWN && GetForegroundWindow() == hwnd) {
                if (!locked)
                    capture(hwnd);
            } else if (!locked) {
                lastX = x;
                lastY = y;
                SetCapture(hwnd);
            }
            return 0;
        case WM_LBUTTONUP:
        case WM_RBUTTONUP:
            if (msg == WM_LBUTTONUP && tapPending && GetCapture() == hwnd && height && width) {
                if (locked)
                    shore_event(state, ShoreTap, 0, 0);
                else if (UINT(x) < width && UINT(y) < height)
                    shore_event(state, ShoreTap, (2.f * x - width) / height, (height - 2.f * y) / height);
            }
            tapPending = false;
            if (!locked)
                release(hwnd);
            return 0;
        case WM_MOUSEWHEEL:
            shore_event(state, ShoreZoom, -.09f * GET_WHEEL_DELTA_WPARAM(wp) / WHEEL_DELTA, 0);
            return 0;
        case WM_MOUSEMOVE:
            if (GetCapture() != hwnd || !height || !width)
                return 0;
            if (locked && GetForegroundWindow() != hwnd) {
                clear(hwnd);
                return 0;
            }
            if (locked) {
                // WM_MOUSEMOVE may still describe a position before the warp.
                POINT p;
                if (!GetCursorPos(&p) || !ScreenToClient(hwnd, &p))
                    return 0;
                int dx = p.x - int(width / 2), dy = p.y - int(height / 2);
                if (dx || dy) {
                    tapPending = false;
                    shore_event(state, ShoreLook, float(dx), float(dy));
                    center(hwnd);
                }
            } else {
                if (x != lastX || y != lastY)
                    tapPending = false;
                bool pan = !walking && (wp & (MK_RBUTTON | MK_SHIFT));
                float scale = pan ? .69f / height : 1.f;
                shore_event(state, pan ? ShorePan : ShoreLook, (x - lastX) * scale, (y - lastY) * scale);
                lastX = x;
                lastY = y;
            }
            return 0;
        }
        return DefWindowProcW(hwnd, msg, wp, lp);
    }
    bool verify(HWND hwnd, UINT i, const AquaFrame &f) {
        switch (i) {
        case 1:
            if (!walking)
                return false;
            initialHeight = f.eyeTime[1];
            SendMessageW(hwnd, WM_KEYDOWN, 'W', 0);
            SendMessageW(hwnd, WM_KEYDOWN, VK_UP, 0);
            SendMessageW(hwnd, WM_KEYUP, 'W', 0);
            if (held != 8)
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, 'C', 0);
            break;
        case 8:
            if (f.eyeTime[1] >= initialHeight)
                return false;
            SendMessageW(hwnd, WM_KILLFOCUS, 0, 0);
            if (held || locked)
                return false;
            SetWindowPos(hwnd, nullptr, 0, 0, 800, 540, SWP_NOMOVE | SWP_NOZORDER);
            SendMessageW(hwnd, WM_KEYDOWN, VK_ESCAPE, 0);
            break;
        case 9:
            if (walking || width > 800 || height > 540)
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, 'F', 0);
            break;
        case 10:
            if (!walking)
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, VK_ESCAPE, 0);
            SendMessageW(hwnd, WM_KEYDOWN, '1', 0);
            break;
        case 11:
            if (walking)
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, VK_OEM_6, 0);
            SendMessageW(hwnd, WM_KEYDOWN, VK_OEM_4, 0);
            break;
        case 12:
            SendMessageW(hwnd, WM_LBUTTONDOWN, MK_LBUTTON, MAKELPARAM(width / 2, height / 2));
            SendMessageW(hwnd, WM_LBUTTONUP, 0, MAKELPARAM(width / 2, height / 2));
            break;
        case 13:
            if (f.lightUp[3] <= 0.f || tapPending)
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, '2', 0);
            break;
        case 14:
            if (walking)
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, VK_OEM_4, 0);
            break;
        case 15:
            puts("Win32 walk / crouch / focus / resize / swimmer / tap / crawler (offscreen) OK");
            DestroyWindow(hwnd);
        }
        return true;
    }
};
