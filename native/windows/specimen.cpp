#include "host.h"
extern "C" bool specimen_playing(const void *);
struct Specimen : Renderer {
    UINT split = 0;
    Specimen() : Renderer(4) {}
    void pipelines(const char *source) {
        signature();
        static const DrawProgram programs[] = {
            {PassBackdrop,       "fullScreen",       "specimenBackdrop"},
            {PassSolid,          "specimenVertex",   "specimenFragment"},
            {PassFilm,           "specimenVertex",   "specimenFragment"},
            {PassSpecimenShadow, "specimenShadow",   nullptr},
        };
        makeDraws(source, programs);
    }
    void render(const AquaModelDraw &draw, Resource *dst) {
        startTiming();
        begin(draw);
        viewport(shadowSize, shadowSize);
        flow.specimen = true;
        recordStep(StepExhibitShadow);
        beginTarget(PassSpecimenShadow);
        useDraw(PassSpecimenShadow);
        cmd->DrawIndexedInstanced(split, 1, 0, 0, 0);
        transition(shadow.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        viewport(w, h);
        recordStep(StepExhibit);
        beginTarget(PassBackdrop);
        cmd->SetDescriptorHeaps(1, &srv.p);
        cmd->SetGraphicsRootDescriptorTable(gpu::specimen::exhibit, srv->GetGPUDescriptorHandleForHeapStart());
        useDraw(PassBackdrop);
        cmd->DrawInstanced(3, 1, 0, 0);
        useDraw(PassSolid);
        cmd->DrawIndexedInstanced(split, 1, 0, 0, 0);
        useDraw(PassFilm);
        cmd->DrawIndexedInstanced(end - split, 1, split, 0, 0);
        transition(shadow.p, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        recordStep(StepExhibitResolve);
        finish(dst);
    }
    bool encode(void *state, float dt, Resource *dst, AquaFrame &frame) {
        AquaModelDraw draw;
        if (!specimen_frame(state, dt, float(w) / h, &draw, sizeof(draw)))
            return false;
        frame = draw.frame;
        render(draw, dst);
        return true;
    }
    void accept(void *) {}
};
#include "specimen_controls.h"
#include "window.h"
int specimen_run(void *state, const char *shader, const AquaVertex *v, size_t len, const uint32_t *ix,
                 const AquaShoreRanges *ranges, const AquaPng *png, const char *path, void *rec) {
    Host host(path);
    Specimen r;
    r.start();
    r.pipelines(shader);
    r.textures(*png);
    r.split = (UINT)ranges->translucentStart;
    r.geometry(v, len, ix, ranges->end);
    if (path)
        return replay(r, state, rec, path, 1600, 1000);

    Window<SpecimenControls> window({state, specimen_playing(state)});
    return window.run(r, host.test);
}

extern "C" int specimen_check_shaders(const char *source) {
    auditShaders = true;
    Host host("");
    Specimen r;
    r.start();
    r.pipelines(source);
    r.checkDraws(true);
    puts("OK,specimen");
    return 0;
}
