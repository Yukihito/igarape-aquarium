#pragma once
#define WIN32_LEAN_AND_MEAN
#define NOMINMAX
#include <windows.h>
#include <windowsx.h>
#include <dxgi1_4.h>
#include <d3d12.h>
#include <d3dcompiler.h>
#include <wincodec.h>
#include <stdio.h>
extern "C" {
#include "../scene.h"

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
    if (auditShaders)
        printf("compile,%s,%s,%.4f,%zu\n", name, target, (now() - start) * 1000., blob->GetBufferSize());
}
#include "images.h"
#include "renderer.h"
static double now() {
    LARGE_INTEGER t, f;
    QueryPerformanceCounter(&t);
    QueryPerformanceFrequency(&f);
    return double(t.QuadPart) / f.QuadPart;
}
struct Host {
    bool test;
    Host(const char *path) {
        test = GetEnvironmentVariableW(L"IGARAPE_TEST_WINDOW", nullptr, 0) > 0;
        interactive = !path && !test;
        if (interactive)
            FreeConsole();
        CHECK(CoInitializeEx(nullptr, COINIT_MULTITHREADED));
    }
    ~Host() { CoUninitialize(); }
};
template <class Scene> int replay(Scene &r, void *state, void *rec, const char *path, UINT w, UINT h) {
    r.resize(w, h);
    if (rec) {
        wchar_t file[32768];
        if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, file, 32750))
            return 1;
        wcscat(file, L"/device.txt");
        FILE *out = _wfopen(file, L"wb");
        if (!out)
            return 1;
        fprintf(out, "%ux%u / MSAA %u / mirror %u / %s / Direct3D 12\n",
                r.w, r.h, r.samples, r.mirrorSamples, r.name);
        fclose(out);
    }
    float aspect = float(r.w) / r.h;
    for (uint32_t i = 0;; i++) {
        const char *png = rec ? capture_input(rec, state, i, aspect) : path;
        if (!png)
            return 0;
        AquaFrame frame;
        double t = now();
        if (!r.encode(state, i ? 1.f / 60.f : 0.f, r.result.p, frame))
            return 1;
        double cpu = (now() - t) * 1000.;
        if (*png)
            r.copy();
        r.submit();
        r.accept(state);
        double gpu = r.gpuMS();
        if (*png) {
            r.save(png);
            r.diagnostics(png);
        }
        if (!rec)
            return 0;
        if (!capture_sample(rec, state, i, &frame, cpu, gpu, -1, r.roadReused))
            return 1;
    }
}
