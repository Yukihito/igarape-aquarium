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
bool specimen_playing(const void *);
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
        MessageBoxA(nullptr, message, "Specimen / Direct3D 12", MB_ICONERROR);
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

static void compile(const char *shader, const char *name, const char *target, Ref<ID3DBlob> &blob) {
    Ref<ID3DBlob> errors;
    HRESULT hr = D3DCompile(shader, strlen(shader), "specimen.hlsl", nullptr, nullptr, name, target,
                            D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, blob.put(), errors.put());
    if (FAILED(hr) && errors.p)
        fprintf(stderr, "%s\n", (const char *)errors->GetBufferPointer());
    if (FAILED(hr))
        fail(name, hr);
}
#include "images.h"
#include "renderer.h"
static double now() {
    LARGE_INTEGER t, f;
    QueryPerformanceCounter(&t);
    QueryPerformanceFrequency(&f);
    return double(t.QuadPart) / f.QuadPart;
}
static int replay(Renderer &r, void *state, void *rec, const char *path) {
    r.resize(1600, 1000);
    if (rec) {
        wchar_t file[32768];
        if (!MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, path, -1, file, 32750))
            return 1;
        wcscat(file, L"/device.txt");
        FILE *out = _wfopen(file, L"wb");
        if (!out)
            return 1;
        fprintf(out, "%ux%u / MSAA 4 / mirror 0 / %s / Direct3D 12\n", r.w, r.h, r.name);
        fclose(out);
    }
    float aspect = float(r.w) / r.h;
    for (uint32_t i = 0;; i++) {
        const char *png = rec ? capture_input(rec, state, i, aspect) : path;
        if (!png)
            return 0;
        AquaModelDraw draw;
        double t = now();
        if (!specimen_frame(state, i ? 1.f / 60.f : 0.f, aspect, &draw, sizeof(draw)))
            return 1;
        r.render(draw, r.result.p);
        double cpu = (now() - t) * 1000.;
        if (*png)
            r.copy();
        r.submit();
        double gpu = r.gpuMS();
        if (*png) {
            r.images.save(png, r.w, r.h, r.stride(), Renderer::map(r.staging.p, true));
            r.staging->Unmap(0, nullptr);
        }
        if (!rec)
            return 0;
        if (!capture_sample(rec, state, i, &draw.frame, cpu, gpu, -1, false))
            return 1;
    }
}
#include "window.h"
int specimen_run(void *state, const char *shader, const AquaVertex *v, size_t len, const uint32_t *ix,
                 const AquaShoreRanges *ranges, const AquaPng *png, const char *path, void *rec) {
    bool test = GetEnvironmentVariableW(L"IGARAPE_TEST_WINDOW", nullptr, 0) > 0;
    interactive = !path && !test;
    if (interactive)
        FreeConsole();
    struct Apartment {
        Apartment() { CHECK(CoInitializeEx(nullptr, COINIT_MULTITHREADED)); }
        ~Apartment() { CoUninitialize(); }
    } apartment;
    Renderer r;
    r.start();
    r.pipelines(shader);
    r.textures(*png);
    r.split = (UINT)ranges->translucentStart;
    r.end = (UINT)ranges->end;
    r.upload(r.vertex, v, (UINT)len, D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER);
    r.upload(r.index, ix, 4 * r.end, D3D12_RESOURCE_STATE_INDEX_BUFFER);
    if (path)
        return replay(r, state, rec, path);

    Window window{state, specimen_playing(state)};
    return window.run(r, test);
}
