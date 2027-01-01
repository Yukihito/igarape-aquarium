#include "host.h"
extern "C" bool specimen_playing(const void *);
extern "C" UINT capture_tissue_mode(const void *);
extern "C" bool capture_mount_4k(const void *);
struct Specimen {
    Renderer renderer{4};
    static constexpr bool roadReused = false;
    UINT split = 0;
    void resize(UINT width, UINT height, HWND hwnd = nullptr) { renderer.resize(width, height, hwnd); }
    void diagnostics(const char *) {}
    void pipelines(const char *source) {
        renderer.signature();
        static const DrawProgram programs[] = {
            {PassBackdrop,       "fullScreen",       "specimenBackdrop"},
            {PassSolid,          "specimenVertex",   "specimenFragment"},
            {PassFilm,           "specimenVertex",   "specimenFragment"},
            {PassSpecimenShadow, "specimenShadow",   nullptr},
        };
        renderer.makeDraws(source, programs);
    }
    void render(const AquaModelDraw &draw, Resource *dst) {
        renderer.startTiming();
        renderer.begin(draw);
        renderer.viewport(shadowSize, shadowSize);
        renderer.flow.specimen = true;
        renderer.recordStep(StepExhibitShadow);
        renderer.beginTarget(PassSpecimenShadow);
        renderer.useDraw(PassSpecimenShadow);
        renderer.cmd->DrawIndexedInstanced(split, 1, 0, 0, 0);
        renderer.transition(renderer.shadow.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        renderer.viewport(renderer.w, renderer.h);
        renderer.recordStep(StepExhibit);
        renderer.beginTarget(PassBackdrop);
        renderer.cmd->SetDescriptorHeaps(1, &renderer.srv.p);
        renderer.cmd->SetGraphicsRootDescriptorTable(gpu::specimen::exhibit, renderer.srv->GetGPUDescriptorHandleForHeapStart());
        renderer.useDraw(PassBackdrop);
        renderer.cmd->DrawInstanced(3, 1, 0, 0);
        renderer.useDraw(PassSolid);
        renderer.cmd->DrawIndexedInstanced(split, 1, 0, 0, 0);
        renderer.useDraw(PassFilm);
        renderer.cmd->DrawIndexedInstanced(renderer.end - split, 1, split, 0, 0);
        renderer.transition(renderer.shadow.p, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        renderer.recordStep(StepExhibitResolve);
        renderer.finish(dst);
    }
    bool encode(void *state, float dt, Resource *dst, AquaFrame &frame) {
        AquaModelDraw draw;
        if (!specimen_frame(state, dt, float(renderer.w) / renderer.h, &draw, sizeof(draw)))
            return false;
        frame = draw.frame;
        render(draw, dst);
        return true;
    }
    bool checkTargets(SizeTrial, unsigned, unsigned) const { return renderer.flow.specimen; }
    void accept(void *) {}
};
#include "specimen_controls.h"
#include "window.h"
int specimen_run(void *state, const char *shader, const AquaVertex *v, size_t len, const uint32_t *ix,
                 const AquaShoreRanges *ranges, const AquaPng *png, const char *path, void *rec) {
    Host host(path);
    Specimen app;
    app.renderer.start();
    bool study = rec && capture_mount_4k(rec);
    UINT mode = study ? capture_tissue_mode(rec) : 0;
    if (mode) {
        size_t size = strlen(shader) + 80;
        char *variant = (char *)malloc(size);
        if (!variant) fail("tissue source", E_OUTOFMEMORY);
        snprintf(variant, size, "#define TISSUE_MODE %u\n%s", mode, shader);
        app.pipelines(variant);
        free(variant);
    } else {
        app.pipelines(shader);
    }
    app.renderer.textures(*png);
    app.split = (UINT)ranges->translucentStart;
    app.renderer.geometry(v, len, ix, ranges->end);
    if (host.lifetimes)
        return checkLifetimes(app, state);
    if (study) {
        ReplayCrop fin{1536, 1232, 512, 288};
        return replay(app, state, rec, path, 3840, 2160, &fin);
    }
    if (path)
        return replay(app, state, rec, path, 1600, 1000);

    Window<SpecimenControls> window({state, specimen_playing(state)});
    return window.run(app, host.test);
}

extern "C" int specimen_check_shaders(const char *source) {
    auditShaders = true;
    Host host("");
    Specimen app;
    app.renderer.start();
    app.pipelines(source);
    app.renderer.checkDraws(true);
    puts("OK,specimen");
    return 0;
}
