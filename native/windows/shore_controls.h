#include <xinput.h>
// Mouse deltas use client coordinates. Recenter only while walking in the
// foreground. A focus change always releases the pointer and held keys.
struct ShoreControls {
    void *state;
    bool walking;
    shore::Quality &quality;
    const shore::Mirror &reflection;
    Renderer &renderer;
    const Ref<Resource> &road;
    DWORD pad = XUSER_MAX_COUNT;
    ULONGLONG nextScan = 0;
    WORD buttons = 0;
    bool neutral = false;
    bool playing = true, dirty = true;
    UINT width = 0, height = 0, held = 0;
    bool locked = false, resumePointer = false, tapPending = false;
    int lastX = 0, lastY = 0;
    float initialHeight = 0, pausedTime = 0;
    float testForward[3] = {};
    void formatTitle(wchar_t (&text)[640], const wchar_t *adapter) const {
        const wchar_t *label = L"通常（2× MSAA・反射 50%・影 2048）";
        if (quality == shore::Quality::High)
            label = renderer.mirrorSamples == 4 ? L"高画質（4× MSAA・反射 75%・影 4096）"
                                                : L"高画質（2× MSAA・反射 75%・影 4096）";
        swprintf(text, 640, L"浅瀬    /    %ls%ls    Q  切り替え    V  水際の上下 %ls    N  表面張力 %ls    |    %ls    ·    DirectX 12    |    "
                 L"F  歩行・鑑賞     WASD  移動     クリック  見回す・水面を叩く     C  しゃがむ     "
                 L"1  アノマロカリス     2  三葉虫     Esc  戻る", label,
                 quality == shore::Quality::High && renderer.waterDXR ?
                     (renderer.shoreDXR ? L"・DXR 屈折＋水際反射" : L"・DXR 屈折") : L"",
                 renderer.movingBank ? L"ON" : L"OFF", renderer.meniscus ? L"ON" : L"OFF", adapter);
    }
    void toggleQuality(HWND hwnd) {
        // Only queue the change here. The render loop also handles concurrent WM_SIZE.
        using shore::Quality;
        quality = quality == Quality::Normal ? Quality::High : Quality::Normal;
        refreshTitle(hwnd);
    }
    void refreshTitle(HWND hwnd) {
        dirty = true;
        wchar_t title[640], adapter[512];
        MultiByteToWideChar(CP_UTF8, 0, renderer.name, -1, adapter, 512);
        formatTitle(title, adapter);
        SetWindowTextW(hwnd, title);
    }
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
    ShoreAction back() const {
        return walking || shore_can_resume(state) ? ShoreWalk : ShoreReset;
    }
    struct Aim {
        float x, y;
    };
    static Aim rightStick(SHORT x, SHORT y) {
        // XInput reports raw counts even when a released stick rests
        // off centre. Rescale the remaining travel, including diagonals.
        constexpr float dead = XINPUT_GAMEPAD_RIGHT_THUMB_DEADZONE;
        float radius = sqrtf(float(x) * x + float(y) * y);
        if (radius <= dead)
            return {};
        float speed = (fminf(radius, 32767.f) - dead) / (32767.f - dead);
        return {speed * x / radius, speed * y / radius};
    }
    void samplePad(HWND hwnd, const XINPUT_GAMEPAD &g) {
        const WORD pressed = g.wButtons & ~buttons;
        buttons = g.wButtons;
        Aim aim = rightStick(g.sThumbRX, g.sThumbRY);
        if (!neutral) {
            // Reconnecting or returning from another app must not inherit a
            // held command, drift the view or continue zooming.
            auto centered = [](SHORT x, SHORT y) { return float(x) * x + float(y) * y < 4500.f * 4500.f; };
            neutral = centered(g.sThumbLX, g.sThumbLY) && aim.x == 0 && aim.y == 0 &&
                      g.bLeftTrigger < 20 && g.bRightTrigger < 20;
            return;
        }
        if (pressed & XINPUT_GAMEPAD_BACK)
            toggleQuality(hwnd);
        auto axis = [](SHORT s) { return s / (s < 0 ? 32768.f : 32767.f); };
        shore_event(state, ShoreStick, axis(g.sThumbLX), axis(g.sThumbLY));
        // A mode transition sees the current movement before clearing it.
        const struct { WORD mask; ShoreAction action; bool enabled; } map[] = {
            {XINPUT_GAMEPAD_Y, ShoreWalk, true}, {XINPUT_GAMEPAD_B, back(), true},
            {XINPUT_GAMEPAD_A, ShoreCrouch, walking}, {XINPUT_GAMEPAD_X, ShoreTap, true},
            {XINPUT_GAMEPAD_START, ShorePause, true},
            {XINPUT_GAMEPAD_LEFT_SHOULDER, ShorePrevious, !walking},
            {XINPUT_GAMEPAD_RIGHT_SHOULDER, ShoreNext, !walking},
            {XINPUT_GAMEPAD_DPAD_LEFT, ShoreSwimmer, true},
            {XINPUT_GAMEPAD_DPAD_RIGHT, ShoreCrawler, true},
            {XINPUT_GAMEPAD_DPAD_UP, ShoreOverview, !walking},
            {XINPUT_GAMEPAD_DPAD_DOWN, walking ? ShoreReset : ShoreStreet, true}};
        for (auto entry : map) {
            if (entry.enabled && (pressed & entry.mask)) {
                command(hwnd, entry.action);
                break;
            }
        }
        shore_event(state, ShoreCalibratedAim, aim.x, aim.y);
        shore_event(state, ShoreTriggers, g.bLeftTrigger / 255.f, g.bRightTrigger / 255.f);
    }
    void detachPad() {
        pad = XUSER_MAX_COUNT;
        neutral = false;
        buttons = 0;
        shore_event(state, ShoreStick, 0, 0);
        shore_event(state, ShoreCalibratedAim, 0, 0);
        shore_event(state, ShoreTriggers, 0, 0);
    }
    void poll(HWND hwnd) {
        if (GetForegroundWindow() != hwnd || GetFocus() != hwnd) {
            if (pad != XUSER_MAX_COUNT)
                detachPad();
            return;
        }
        XINPUT_STATE input = {};
        if (pad != XUSER_MAX_COUNT) {
            if (XInputGetState(pad, &input) == ERROR_SUCCESS) {
                samplePad(hwnd, input.Gamepad);
                return;
            }
            detachPad();
        }
        // Avoid querying absent devices at the display refresh rate.
        ULONGLONG now = GetTickCount64();
        if (now < nextScan)
            return;
        nextScan = now + 1000;
        for (DWORD i = 0; i < XUSER_MAX_COUNT; i++) {
            if (XInputGetState(i, &input) == ERROR_SUCCESS) {
                pad = i;
                samplePad(hwnd, input.Gamepad);
                break;
            }
        }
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
            detachPad();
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
            case 'V':
                renderer.movingBank = !renderer.movingBank;
                renderer.meniscus = renderer.movingBank;
                refreshTitle(hwnd);
                break;
            case 'N':
                renderer.movingBank = true;
                renderer.meniscus = !renderer.meniscus;
                refreshTitle(hwnd);
                break;
            case 'Q':
                toggleQuality(hwnd);
                break;
            case VK_ESCAPE:
                command(hwnd, back());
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
            case '6':
                command(hwnd, ShoreSunbeams);
                break;
            case '0':
                command(hwnd, ShoreCutting);
                break;
            case 'G':
                command(hwnd, ShoreGrain);
                break;
            case 'B':
                command(hwnd, ShoreSpill);
                break;
            case 'E':
                command(hwnd, ShoreAdaptation);
                break;
            case 'P':
                command(hwnd, ShoreFocusDrift);
                break;
            case 'O':
                command(hwnd, ShoreDepthOfField);
                break;
            case 'I':
                command(hwnd, ShoreBounce);
                break;
            case 'L':
                command(hwnd, ShoreProbes);
                break;
            case 'M':
                command(hwnd, ShoreMicro);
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
    bool checkQuality(HWND hwnd, bool high) const {
        auto &m = reflection;
        UINT w = high ? (width * 3 + 3) / 4 : (width + 1) / 2;
        UINT h = high ? (height * 3 + 3) / 4 : (height + 1) / 2;
        wchar_t title[640];
        if (!GetWindowTextW(hwnd, title, 640) || !wcsstr(title, high ? L"75%" : L"50%"))
            return false;
        if (renderer.tracingWater != (high && renderer.waterDXR) ||
            (wcsstr(title, L"DXR 屈折") != nullptr) != renderer.tracingWater ||
            (wcsstr(title, L"水際反射") != nullptr) != (high && renderer.shoreDXR))
            return false;
        const auto sun = renderer.shadow->GetDesc();
        const UINT side = high ? 4096 : 2048;
        if (!wcsstr(title, high ? L"影 4096" : L"影 2048") || renderer.sunSize != side ||
            sun.Width != side || sun.Height != side || sun.SampleDesc.Count != 1)
            return false;
        Resource *images[] = {m.reflected.p, m.reflectedZ.p, m.mirror.p};
        for (auto *image : images)
            if (image->GetDesc().Width != w || image->GetDesc().Height != h)
                return false;
        UINT count = high && renderer.mirrorSamples == 4 ? 4 : 2;
        if (!wcsstr(title, count == 4 ? L"4× MSAA" : L"2× MSAA") || renderer.samples != count ||
            renderer.targets.color->GetDesc().SampleDesc.Count != count ||
            renderer.targets.z->GetDesc().SampleDesc.Count != count ||
            (road.p && road->GetDesc().SampleDesc.Count != count))
            return false;
        printf("quality,%u,%u,%u,%u,%u,%u,%u\n", width, height, w, h, count, UINT(road.p != nullptr), side);
        return true;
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
        case 15: {
            // Simulate a pad attached with Y already down, then a new
            // press, a held button and a disconnect during a turn.
            XINPUT_GAMEPAD g = {};
            g.wButtons = XINPUT_GAMEPAD_Y;
            samplePad(hwnd, g);
            samplePad(hwnd, g);
            if (walking)
                return false;
            samplePad(hwnd, {});
            samplePad(hwnd, g);
            samplePad(hwnd, g);
            if (!walking)
                return false;
            g.sThumbRX = 32767;
            samplePad(hwnd, g);
            SendMessageW(hwnd, WM_KILLFOCUS, 0, 0);
            samplePad(hwnd, g);
            if (neutral || !walking)
                return false;
            samplePad(hwnd, {});
            g = {};
            g.wButtons = XINPUT_GAMEPAD_B;
            samplePad(hwnd, g);
            if (walking)
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, '6', 0);
            break;
        }
        case 16:
        case 17: {
            if (i == 16) {
                if (!renderer.meniscus || !renderer.movingBank) return false;
                SendMessageW(hwnd, WM_KEYDOWN, 'N', 0);
                SendMessageW(hwnd, WM_KEYDOWN, 'N', 1u << 30);
                if (renderer.meniscus || !renderer.movingBank) return false;
                SendMessageW(hwnd, WM_KEYDOWN, 'V', 0);
                if (renderer.meniscus || renderer.movingBank) return false;
            } else {
                SendMessageW(hwnd, WM_KEYDOWN, 'V', 0);
                if (!renderer.meniscus || !renderer.movingBank) return false;
            }
            const char keys[] = "GBEPOILM";
            for (auto k : keys)
                if (k) SendMessageW(hwnd, WM_KEYDOWN, k, 0);
            if (shoreDetails(state) != (i == 16 ? 7u : 0u) ||
                shore_effect_enabled(state, ShoreDepthOfField) != (i == 17))
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, i == 16 ? '5' : '0', 0);
            break;
        }
        case 18:
        case 19:
        case 20: {
            // Turn slowly, then let the stick settle off centre. Keep
            // sampling the same residual value just as XInput does.
            if (i == 19 && !memcmp(testForward, f.forward, sizeof(testForward)))
                return false;
            if (i == 20 && memcmp(testForward, f.forward, sizeof(testForward))) {
                printf("Right stick drift: forward.x %.8f -> %.8f\n", testForward[0], f.forward[0]);
                return false;
            }
            memcpy(testForward, f.forward, sizeof(testForward));
            XINPUT_GAMEPAD g = {};
            g.sThumbRX = i == 18 ? 9400 : 6000;
            samplePad(hwnd, g);
            break;
        }
        case 21: {
            if (memcmp(testForward, f.forward, sizeof(testForward)))
                return false;
            constexpr int edge = XINPUT_GAMEPAD_RIGHT_THUMB_DEADZONE;
            Aim slow = rightStick(edge + 1, 0), diagonal = rightStick(-32768, 32767);
            if (rightStick(0, -edge).y != 0 || rightStick(6000, -6000).x != 0 ||
                rightStick(6300, -6300).y >= 0 || slow.x <= 0 || slow.x > .0001f ||
                fabsf(diagonal.x + .7071f) > .0001f || fabsf(diagonal.y - .7071f) > .0001f)
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, 'Q', 0);
            SendMessageW(hwnd, WM_KEYDOWN, 'Q', 1u << 30);
            SendMessageW(hwnd, WM_KEYUP, 'Q', 1u << 30);
            break;
        }
        case 22:
            if (!checkQuality(hwnd, true))
                return false;
            SetWindowPos(hwnd, nullptr, 0, 0, 671, 499, SWP_NOMOVE | SWP_NOZORDER);
            break;
        case 23: {
            if (!checkQuality(hwnd, true))
                return false;
            XINPUT_GAMEPAD g = {};
            samplePad(hwnd, g);
            g.wButtons = XINPUT_GAMEPAD_BACK;
            samplePad(hwnd, g);
            samplePad(hwnd, g);
            break;
        }
        case 24: {
            if (!checkQuality(hwnd, false))
                return false;
            SendMessageW(hwnd, WM_KEYDOWN, '3', 0);
            SendMessageW(hwnd, WM_KEYDOWN, VK_SPACE, 0);
            break;
        }
        case 25:
            pausedTime = f.eyeTime[3];
            SendMessageW(hwnd, WM_KEYDOWN, 'N', 0);
            break;
        case 36:
        case 48:
        case 60: {
            if (f.eyeTime[3] != pausedTime || !checkQuality(hwnd, i == 48) ||
                (renderer.mirrorSamples == 4 && !road.p && !GetEnvironmentVariableW(L"IGARAPE_LIVE_ROAD", nullptr, 0)))
                return false;
            if (!renderer.movingBank || renderer.meniscus != (i == 60)) return false;
            if (i == 48) SendMessageW(hwnd, WM_KEYDOWN, 'N', 0);
            if (i < 60) {
                SendMessageW(hwnd, WM_KEYDOWN, 'Q', 0);
                break;
            }
            puts("Win32 walk / crouch / focus / resize / swimmer / tap / crawler / optics / simulated pad / drift / paused MSAA and sun map OK");
            DestroyWindow(hwnd);
        }
        }
        return true;
    }
};
