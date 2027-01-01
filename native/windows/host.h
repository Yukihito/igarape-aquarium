#pragma once
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <windowsx.h>
#include <dxgi1_4.h>
#include <d3d12.h>
#include <d3dcompiler.h>
#include <d3d12shader.h>
#include "gpu_bindings.h"
#include <wincodec.h>
#include <stdio.h>
extern "C" {
#include "../scene.h"

bool capture_pass_trace(const void *);
const char *capture_input(void *, void *, uint32_t, float);
bool capture_sample(void *, void *, uint32_t, const AquaFrame *, double, double, int32_t, bool);
}
#include <stdlib.h>
#include <string.h>
static bool interactive = false;
static void fail(const char *op, HRESULT hr) {
    fprintf(stderr, "%s failed (0x%08lx)\n", op, (unsigned long)hr);
    if (interactive) {
        char message[1024];
        snprintf(message, sizeof(message), "%s failed (0x%08lx)", op, (unsigned long)hr);
        MessageBoxA(nullptr, message, "Igarape / Direct3D 12", MB_ICONERROR);
    }
    exit(1);
}
#define CHECK(op)                                                                                            \
    do {                                                                                                     \
        HRESULT result_ = (op);                                                                              \
        if (FAILED(result_))                                                                                 \
            fail(#op, result_);                                                                              \
    } while (0)

template <class T> struct Ref {
    T *p = nullptr;
    Ref() = default;
    Ref(const Ref &) = delete;
    Ref &operator=(const Ref &) = delete;
    Ref(Ref &&other) : p(other.p) { other.p = nullptr; }
    Ref &operator=(Ref &&other) {
        if (this != &other) {
            reset();
            p = other.p;
            other.p = nullptr;
        }
        return *this;
    }
    ~Ref() { reset(); }
    void reset() {
        if (p)
            p->Release();
        p = nullptr;
    }
    T *operator->() const { return p; }
    T **put() {
        reset();
        return &p;
    }
};

// Only the offline audit pays for reflection. Check the actual resources
// retained by FXC for each entry point, including the dimension of each map.
static void checkBindings(const char *entry, ID3DBlob *shader) {
    Ref<ID3D12ShaderReflection> reflection;
    CHECK(D3DReflect(shader->GetBufferPointer(), shader->GetBufferSize(), IID_PPV_ARGS(reflection.put())));
    D3D12_SHADER_DESC desc = {};
    CHECK(reflection->GetDesc(&desc));
    for (UINT i = 0; i < desc.BoundResources; i++) {
        D3D12_SHADER_INPUT_BIND_DESC b = {};
        CHECK(reflection->GetResourceBindingDesc(i, &b));
        bool found = false;
        for (const auto &expected : gpu::expected) {
            if (strcmp(b.Name, expected.name))
                continue;
            found = b.BindCount == 1 && b.BindPoint == expected.slot && b.Type == expected.type &&
                    (expected.dimension == D3D_SRV_DIMENSION_UNKNOWN || b.Dimension == expected.dimension);
            break;
        }
        if (!found) {
            fprintf(stderr, "%s: unexpected binding %s at %u (type %u, dimension %u)\n",
                    entry, b.Name, b.BindPoint, UINT(b.Type), UINT(b.Dimension));
            fail("shader binding", E_INVALIDARG);
        }
    }
}

static double now();
static bool auditShaders = false;
static void compile(const char *shader, const char *name, const char *target, Ref<ID3DBlob> &blob) {
    Ref<ID3DBlob> errors;
    double start = auditShaders ? now() : 0;
    HRESULT hr = D3DCompile(shader, strlen(shader), "embedded.hlsl", nullptr, nullptr, name, target,
                            D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, blob.put(), errors.put());
    if (FAILED(hr) && errors.p)
        fprintf(stderr, "%s\n", (const char *)errors->GetBufferPointer());
    if (FAILED(hr))
        fail(name, hr);
    if (auditShaders) {
        printf("compile,%s,%s,%.4f,%zu\n", name, target, (now() - start) * 1000., blob->GetBufferSize());
        checkBindings(name, blob.p);
    }
}
#include "images.h"
static double now();
#include "renderer.h"
#include "../check_lifetimes.h"
static double now() {
    LARGE_INTEGER t, f;
    QueryPerformanceCounter(&t);
    QueryPerformanceFrequency(&f);
    return double(t.QuadPart) / f.QuadPart;
}
struct Host {
    bool test, lifetimes;
    Host(const char *path) {
        test = GetEnvironmentVariableW(L"IGARAPE_TEST_WINDOW", nullptr, 0) > 0;
        lifetimes = !path && GetEnvironmentVariableW(L"IGARAPE_TEST_LIFETIMES", nullptr, 0) > 0;
        interactive = !path && !test && !lifetimes;
        if (interactive)
            FreeConsole();
        CHECK(CoInitializeEx(nullptr, COINIT_MULTITHREADED));
    }
    ~Host() { CoUninitialize(); }
};
template <class Scene> int checkLifetimes(Scene &app, void *state) {
    Renderer &r = app.renderer;
    unsigned frame = 0;
    for (SizeTrial trial : sizeTrials) {
        for (unsigned i = 0; i < trial.count; ++i, ++frame) {
            app.resize(trial.w, trial.h);
            auto &t = r.targets;
            if (t.color->GetDesc().Width != trial.w || t.z->GetDesc().Height != trial.h ||
                (!i && (t.staging.p || t.copyFence)))
                return 1;
            AquaFrame f;
            if (!app.encode(state, 0, t.result.p, f) || !app.checkTargets(trial, i, frame))
                return 1;
            // No readback during warmup. Reuse the allocation for two
            // copies, then verify its retirement at the next resize.
            bool copy = trial.bake >= 0 && (int)i >= trial.bake;
            if (copy) r.copy();
            r.submitAndWait();
            app.accept(state);
            if (copy != bool(t.staging.p) || (copy && (t.copyFence != r.serial ||
                t.staging->GetDesc().Width != UINT64(trial.h) * r.stride())))
                return 1;
        }
    }
    printf("lifetimes,D3D12,%u,OK\n", frame);
    return 0;
}

// Optional lossless BGRA stream for studying motion. Never enable in timing runs.
struct ReplayCrop {
    UINT x, y, width, height;
    FILE *out = nullptr;
    ~ReplayCrop() { if (out) fclose(out); }
    bool append(Renderer &r) {
        if (!out || !r.targets.copyFence || r.targets.copyFence != r.serial)
            return false;
        auto &buffer = r.targets.staging;
        auto pixels = r.map(buffer.p, true);
        bool ok = true;
        for (UINT i = 0; ok && i < height; ++i)
            ok = fwrite(pixels + (y + i) * r.stride() + x * 4, 4, width, out) == width;
        buffer->Unmap(0, nullptr);
        return ok;
    }
};

template <class Scene> int prepareReplay(Scene &app, void *rec, const char *path, UINT w, UINT h,
                                       ReplayCrop *crop = nullptr) {
    Renderer &r = app.renderer;
    if (rec) r.traceFlow = capture_pass_trace(rec);
    app.resize(w, h);
    if (rec) {
        wchar_t file[32768];
        if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, file, 32750))
            return 1;
        wcscat(file, L"/device.txt");
        FILE *out = _wfopen(file, L"wb");
        if (!out)
            return 1;
        fprintf(out, "%ux%u / MSAA %u / mirror %u / %s / Direct3D 12\n",
                r.outputW, r.outputH, r.samples, r.mirrorSamples, r.name);
        fclose(out);
        if (crop) {
            if (crop->width > w || crop->height > h || crop->x > w - crop->width || crop->y > h - crop->height)
                return 1;
            wcscpy(wcsrchr(file, L'/'), L"/wire.bgra");
            crop->out = _wfopen(file, L"wb");
            if (!crop->out)
                return 1;
        }
    }
    return 0;
}

template <class Scene> int replay(Scene &app, void *state, void *rec, const char *path, UINT w, UINT h,
                                ReplayCrop *crop = nullptr) {
    Renderer &r = app.renderer;
    if (prepareReplay(app, rec, path, w, h, crop)) return 1;
    float aspect = float(r.w) / r.h;
    for (uint32_t i = 0;; i++) {
        const char *png = rec ? capture_input(rec, state, i, aspect) : path;
        if (!png)
            return crop && fflush(crop->out) != 0 ? 1 : 0;
        AquaFrame frame;
        double t = now();
        if (!app.encode(state, i ? 1.f / 60.f : 0.f, r.targets.result.p, frame))
            return 1;
        double cpu = (now() - t) * 1000.;
        if (*png || crop)
            r.copy();
        r.submitAndWait();
        app.accept(state);
        double gpu = r.gpuMS();
        if (crop && !crop->append(r))
            return 1;
        if (*png) {
            r.save(png);
            app.diagnostics(png);
        }
        if (!rec)
            return 0;
        if (!capture_sample(rec, state, i, &frame, cpu, gpu, -1, app.roadReused))
            return 1;
    }
}
