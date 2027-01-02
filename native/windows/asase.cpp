#include "host.h"
#include <math.h>
#include "shore_actions.h"
#include "window.h"
#include "packets.h"
#include "../shore_history.h"
#include "shore_formats.h"
#include "grid.h"
#include "visibility.h"
extern "C" bool capture_cull_clock(const void *);
extern "C" bool capture_world_only(const void *);
extern "C" bool capture_gpu_cull(const void *);
extern "C" bool capture_cull_batch(const void *);
extern "C" const uint8_t *capture_cull_shader(const void *, size_t *);
extern "C" bool capture_check_cull(const void *);
#include "daylight.h"
#include "mirror.h"
#include "water.h"
#include "wave_queue.h"
#include "ray_scene.h"
extern "C" UINT capture_queue_mode(const void *);
#include "bed.h"
#include "lens.h"
extern "C" bool capture_draw_all(const void *);
extern "C" bool capture_live_road(const void *);
extern "C" bool capture_water_layers(const void *);
extern "C" bool capture_gpu_stages(const void *);
extern "C" uint32_t capture_mirror_height(const void *);
extern "C" uint32_t capture_light_scale(const void *, bool);
extern "C" uint32_t capture_internal_height(const void *);
extern "C" uint32_t capture_scene_samples(const void *);
extern "C" bool capture_detail_clip(const void *, uint32_t *, uint32_t *);
extern "C" bool capture_rise_clip(const void *);
extern "C" bool capture_mirror_clip(const void *);
extern "C" bool shore_walking(const void *);
// Translate effective settings, including unavailable resources, at the HLSL boundary.
static UINT shoreDetails(const void *state) {
    return (shore_effect_enabled(state, ShoreBounce) ? 0u : 1u) |
           (shore_effect_enabled(state, ShoreProbes) ? 0u : 2u) |
           (shore_effect_enabled(state, ShoreMicro) ? 0u : 4u);
}
#include "shore_controls.h"
extern "C" bool capture_solar_disc(const void *);
extern "C" bool capture_quality_high(const void *);
extern "C" bool capture_quality_normal(const void *);

// The street uses reversed Z. The sun map keeps near=0.
extern "C" UINT capture_tissue_mode(const void *);
extern "C" UINT capture_scatter_mode(const void *);
extern "C" UINT capture_caustic_mode(const void *);

namespace shore {
struct Shore {
    // Construct the device first and release it after the last resource.
    Renderer renderer;
    IndirectSelection selection;
    Grid grid;
    Daylight daylight;
    // The street footprint and its texture survive window and preset changes.
    static constexpr UINT wideWidth = 1536, wideHeight = wideWidth * 5 / 2;
    Ref<Resource> wideSun;
    Ripples wind;
    WaveQueue waves;
    RayScene rays;
    Bed bed;
    Water water;
    Lens lens;
    UINT detailMask = 0;
    bool roadReused = false;
    UINT causticMode = 0, scatterMode = 0, tissueMode = 0;
    Quality quality = Quality::Normal;
    // Borrowed only during shore_run. Defer GPU geometry and acceleration
    // structures until the first High frame, then refit on each High draw.
    struct RayInputs {
        const char *shader;
        const AquaVertex *vertices;
        UINT count;
        const uint32_t *indices;
    } rayInputs = {};
    bool observe4K = false;
    UINT trialHeight = 0, internalHeight = 0;
    struct ShoreTargets {
        WaterTargets water;
        Mirror reflection;
        LensTargets lens;
        Ref<Resource> road;
    } targets;
    ShoreHistory accepted = emptyShoreHistory(), pending = {};
    bool reuse = !GetEnvironmentVariableW(L"IGARAPE_LIVE_ROAD", nullptr, 0);
    AquaShoreRanges ranges;
    bool cull, worldOnly = false, clockSelection = false;
    double recordTime = 0;
    Shore(const AquaShoreRanges &spans, UINT count = 2)
        : renderer(count), ranges(spans), cull(!GetEnvironmentVariableW(L"IGARAPE_DRAW_ALL", nullptr, 0)) {}
    void upload(const AquaShoreImages &images, AquaRawMap bank, const BYTE *line, size_t width, size_t height) {
        daylight.landscape(renderer, images, bank);
        wind.shoreline(renderer, line, width, height, waves.separate());
        bed.upload(renderer, images.probes);
    }
    void pipelines(const char *source, bool switchable) {
        renderer.mirrorSamples = 4;
        const DXGI_FORMAT formats[] = {scene, depth};
        for (auto format : formats) {
            D3D12_FEATURE_DATA_MULTISAMPLE_QUALITY_LEVELS info = {format, 4};
            CHECK(renderer.dev->CheckFeatureSupport(D3D12_FEATURE_MULTISAMPLE_QUALITY_LEVELS, &info, sizeof(info)));
            if (!info.NumQualityLevels)
                renderer.mirrorSamples = 2;
            if (observe4K) {
                info = {format, renderer.samples};
                CHECK(renderer.dev->CheckFeatureSupport(D3D12_FEATURE_MULTISAMPLE_QUALITY_LEVELS, &info, sizeof(info)));
                if (!info.NumQualityLevels)
                    fail("unsupported scene MSAA", DXGI_ERROR_UNSUPPORTED);
            }
        }
        // Specialize the embedded shader once per observation. Leave the default
        // source (also used by the offline shader audit) on its native 2x path.
        char *variant = nullptr;
        if (renderer.samples != 2 || internalHeight || rays.samples || causticMode || scatterMode || tissueMode) {
            size_t size = strlen(source) + 256;
            variant = (char *)malloc(size);
            if (!variant) fail("MSAA source", E_OUTOFMEMORY);
            snprintf(variant, size, "#define SCENE_SAMPLES %u\n#define SSAA_HEIGHT %u\n#define CAUSTIC_MODE %u\n#define SCATTER_MODE %u\n#define TISSUE_MODE %u\n%s%s",
                     renderer.samples, internalHeight, causticMode, scatterMode, tissueMode, rays.refracting ? "#define RAY_BED 1\n" : rays.samples ? "#define RAY_WATER 1\n" : "", source);
            source = variant;
        }
        if (selection.enabled || auditShaders)
            selection.programs(renderer, source);
        renderer.signature(true);
        grid.pipelines(renderer, source);
        wind.pipelines(renderer, source, grid);
        daylight.pipelines(renderer, source);
        water.pipelines(renderer, source);
        lens.pipelines(renderer, source, grid);
        static const DrawProgram programs[] = {
            {PassSky,            "fullScreen",       "daylight"},
            {PassMirror,         "reflectedStreet",  "surfaceMirror"},
            {PassLeafMirror,     "reflectedStreet",  "leafMirror"},
            {PassWorld,          "streetView",       "streetSurface"},
            {PassLiveRoad,       "street",           "liveRoad"},
            {PassBakeRoad,       "street",           "bakeRoad"},
            {PassLitRoad,        "street",           "litRoad"},
            {PassLeafWorld,      "streetView",       "leafWorld"},
            {PassBody,           "creature",         "shell"},
            {PassWings,          "creature",         "shell"},
            {PassSediment,       "siltVertex",       "siltFragment"},
            {PassFootprints,     "printVertex",      "printRelief"},
            {PassMembranes,      "membraneVertex",   "membraneDepth"},
            {PassSun,            "sun",              nullptr},
            {PassLeafSun,        "sun",              "cutout"},
            {PassWideSun,        "wideSunVertex",    nullptr},
            {PassWideLeaf,       "wideSunVertex",    "cutout"},
            {PassAnimalShadow,   "creatureSun",      nullptr},
            {PassDevelop,        "fullScreen",       "develop"},
            {PassWater,          "fullScreen",       "water"},
            {PassDry,            "fullScreen",       "beforeWater", true},
            {PassColumn,         "fullScreen",       "columnView", true},
            {PassDistance,       "fullScreen",       "distanceView", true},
            {PassShafts,         "fullScreen",       "shafts"},
            {PassHighlights,     "fullScreen",       "extractSun"},
            {PassWaterLens,      "fullScreen",       "water"},
        };
        // Interactive presets share the same device, descriptors and single-sample
        // passes. Fixed-count experiments still compile just their requested variant.
        char *four = nullptr;
        if (switchable && renderer.mirrorSamples == 4) {
            const size_t size = strlen(source) + 64;
            four = (char *)malloc(size);
            if (!four) fail("quality source", E_OUTOFMEMORY);
            snprintf(four, size, "#define SCENE_SAMPLES 4\n%s", source);
            renderer.computePipeline(four, water.resolveRoot.p, water.resolve4, "resolveStreet");
        }
        renderer.makeDraws(source, programs, water.layers, four);
        if (renderer.waterDXR) RayScene::composites(renderer, source);
        free(four);
        free(variant);
    }
    void draw(void *state, const AquaFrame &f, AquaView view, size_t start, size_t stop) {
        if (!clockSelection) return issue(state, f, view, start, stop);
        double t = now();
        issue(state, f, view, start, stop);
        recordTime += now() - t;
    }
    void issue(void *state, const AquaFrame &f, AquaView view, size_t start, size_t stop) {
        if (selection.enabled) {
            selection.draw(renderer, view, start, stop);
            return;
        }
        if (!cull) {
            renderer.cmd->DrawIndexedInstanced(UINT(stop - start), 1, UINT(start), 0, 0);
            return;
        }
        // Negative control for observations: show what a shared camera list loses.
        if (worldOnly) view = AquaViewWorld;
        AquaVisible visible;
        if (!shore_visible(state, &f, view, start, stop, &visible, sizeof(visible)) ||
            visible.spanCount > (stop - start) / 3 || (visible.spanCount && !visible.spans))
            fail("visibility", E_INVALIDARG);
        // Consume each borrowed span before calling back into Rust.
        size_t cursor = start;
        for (size_t i = 0; i < visible.spanCount; i++) {
            auto span = visible.spans[i];
            if (span[0] < cursor || span[0] >= span[1] || span[1] > stop || span[0] % 3 || span[1] % 3)
                fail("index range", E_INVALIDARG);
            renderer.cmd->DrawIndexedInstanced(UINT(span[1] - span[0]), 1, UINT(span[0]), 0, 0);
            cursor = span[1];
        }
    }
    void resizeMirror() {
        auto size = mirrorSize(renderer.w, renderer.h, quality, trialHeight);
        targets.reflection.resize(renderer, grid, size, observe4K);
        if (!renderer.waterDXR) return;
        renderer.tracingWater = quality == Quality::High;
        if (renderer.tracingWater && !rays.active()) {
            rays.samples = 1;
            rays.refracting = true;
            rays.start(renderer, nullptr, rayInputs.shader, rayInputs.vertices, rayInputs.count,
                       rayInputs.indices, ranges);
        }
        rays.resizeWater(renderer);
    }
    void resize(UINT width, UINT height, HWND hwnd = nullptr) {
        // 4K recordings already selected their map before upload, including
        // earlier High recordings and fixed-resolution shadow experiments.
        if (!observe4K)
            renderer.resizeSun(quality == Quality::High ? shadowSize * 2 : shadowSize);
        const UINT count = water.resolve4.p ? (quality == Quality::High ? 4u : 2u) : renderer.samples;
        const bool changed = count != renderer.samples;
        if (changed) {
            renderer.requireIdle();
            renderer.samples = count;
        }
        if (width == renderer.outputW && height == renderer.outputH) {
            if (changed) {
                targets.road.reset();
                discardRoad(&accepted);
                clearRoadView();
                renderer.sceneTargets(scene);
                water.bindSamples(renderer);
            }
            resizeMirror();
            return;
        }
        renderer.requireIdle();
        targets = {};
        discardRoad(&accepted);
        renderer.resize(width, height, hwnd, scene, internalHeight);
        if (observe4K) {
            auto color = renderer.targets.color->GetDesc(), z = renderer.targets.z->GetDesc();
            printf("scene,%u,%llu,%llu\n", renderer.samples,
                   renderer.dev->GetResourceAllocationInfo(0, 1, &color).SizeInBytes,
                   renderer.dev->GetResourceAllocationInfo(0, 1, &z).SizeInBytes);
        }
        water.resize(renderer, targets.water);
        resizeMirror();
        lens.resize(renderer, targets.lens);
        if (observe4K) {
            UINT64 bytes = 0;
            Resource *images[] = {renderer.targets.color.p, renderer.targets.z.p,
                targets.water.worldColor.p, targets.water.worldZ.p, targets.lens.filmImage.p,
                targets.lens.shafts.p, renderer.targets.result.p};
            for (auto *image : images) {
                auto desc = image->GetDesc();
                bytes += renderer.dev->GetResourceAllocationInfo(0, 1, &desc).SizeInBytes;
            }
            printf("raster,%u,%u,%u,%u,%llu\n", renderer.w, renderer.h, renderer.outputW, renderer.outputH, bytes);
        }
        clearRoadView();
    }
    void clearRoadView() {
        // Bind a null MSAA view until the first stationary frame.
        D3D12_SHADER_RESOURCE_VIEW_DESC sd = {};
        sd.Format = scene;
        sd.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2DMS;
        sd.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
        renderer.dev->CreateShaderResourceView(nullptr, &sd, renderer.slot(renderer.srv.p, gpu::view::savedRoad));
    }
    // Cache only pavement colour. Every visible pixel still receives
    // the current shadow and illumination on every frame.
    void bakeRoad(void *state, const AquaFrame &f) {
        if (!targets.road.p) {
            // savedRoad is shared by every pending draw list.
            renderer.beforeDescriptorChange();
            renderer.image(targets.road, renderer.w, renderer.h, scene, renderer.samples, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, sample);
            renderer.dev->CreateRenderTargetView(targets.road.p, nullptr, renderer.slot(renderer.rtv.p, colorSlot(TargetRoad)));
            renderer.dev->CreateShaderResourceView(targets.road.p, nullptr, renderer.slot(renderer.srv.p, gpu::view::savedRoad));
        }
        renderer.transition(targets.road.p, sample, D3D12_RESOURCE_STATE_RENDER_TARGET);
        renderer.recordStep(StepBake);
        renderer.beginTarget(PassBakeRoad);
        renderer.useDraw(PassBakeRoad);
        draw(state, f, AquaViewWorld, ranges.pavementStart, ranges.detailsStart);
        renderer.transition(targets.road.p, D3D12_RESOURCE_STATE_RENDER_TARGET, sample);
    }
    void drawShadow(void *state, const AquaFrame &lightFrame) {
        renderer.recordStep(StepShadow);
        if (updateStreetSun(&pending, &lightFrame)) {
            if (accepted.sunReady) renderer.transition(wideSun.p, sample, D3D12_RESOURCE_STATE_DEPTH_WRITE);
            renderer.viewport(wideWidth, wideHeight);
            renderer.beginTarget(PassWideSun);
            renderer.useDraw(PassWideSun);
            // The local shadow list would cut away distant trees and cables.
            renderer.cmd->DrawIndexedInstanced(UINT(ranges.foliageStart), 1, 0, 0, 0);
            renderer.useDraw(PassWideLeaf);
            renderer.cmd->DrawIndexedInstanced(UINT(ranges.pavementStart - ranges.foliageStart),
                                               1, UINT(ranges.foliageStart), 0, 0);
            renderer.endTarget();
            renderer.transition(wideSun.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, sample);
        }
        renderer.viewport(renderer.sunSize, renderer.sunSize);
        renderer.beginTarget(PassSun);
        renderer.useDraw(PassSun);
        draw(state, lightFrame, AquaViewShadow, 0, ranges.foliageStart);
        draw(state, lightFrame, AquaViewShadow, ranges.detailsStart, ranges.animalsStart);
        renderer.useDraw(PassAnimalShadow);
        draw(state, lightFrame, AquaViewShadow, ranges.animalsStart, ranges.end);
        renderer.useDraw(PassLeafSun);
        draw(state, lightFrame, AquaViewShadow, ranges.foliageStart, ranges.pavementStart);
        renderer.transition(renderer.shadow.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
    }
    void drawMirror(void *state, const AquaFrame &lightFrame) {
        // The mirrored view has its own frustum and a clip plane at y=0.
        // Resolve against clear black to keep partial coverage of thin wires.
        renderer.recordStep(StepMirror);
        renderer.viewport(targets.reflection.mw, targets.reflection.mh);
        renderer.beginTarget(PassMirror, true);
        renderer.useDraw(PassMirror);
        draw(state, lightFrame, AquaViewMirror, 0, ranges.foliageStart);
        renderer.useDraw(PassLeafMirror);
        draw(state, lightFrame, AquaViewMirror, ranges.foliageStart, ranges.pavementStart);
        targets.reflection.finish(renderer, grid);
    }
    void drawStreet(void *state, const AquaFrame &f, UINT plumeCount) {
        renderer.viewport(renderer.w, renderer.h);
        auto action = planRoad(&pending, &f, (detailMask & 4) != 0, reuse);
        if (action == RoadBake) {
            bakeRoad(state, f);
            roadBaked(&pending);
        }
        const bool useRoad = action != RoadLive;
        roadReused = action == RoadReuse;
        if (roadReused)
            renderer.flow.imported |= ImgRoad;
        renderer.recordStep(StepStreet);
        renderer.beginTarget(PassSky);
        renderer.useDraw(PassSky);
        renderer.cmd->DrawInstanced(3, 1, 0, 0);
        renderer.useDraw(PassWorld);
        draw(state, f, AquaViewWorld, 0, ranges.foliageStart);
        renderer.recordStep(useRoad ? StepCached : StepLive);
        if (rays.roadRays()) rays.trace(renderer, wind.plants.p);
        renderer.useDraw(useRoad ? PassLitRoad : PassLiveRoad);
        draw(state, f, AquaViewWorld, ranges.pavementStart, ranges.detailsStart);
        if (rays.sunRays >= 0) rays.finishRoad(renderer);
        renderer.recordStep(StepDetail);
        renderer.useDraw(PassWorld);
        if (rays.indirect()) renderer.cmd->SetPipelineState(rays.detail.p);
        draw(state, f, AquaViewWorld, ranges.detailsStart, ranges.animalsStart);
        renderer.useDraw(PassBody);
        draw(state, f, AquaViewWorld, ranges.animalsStart, ranges.translucentStart);
        renderer.useDraw(PassLeafWorld);
        draw(state, f, AquaViewWorld, ranges.foliageStart, ranges.pavementStart);
        bed.drawSediment(renderer, plumeCount);
        // In High the bent ray sorts membranes over the resolved opaque
        // surface and motes. Including them here too would leave ghost fins.
        if (renderer.tracingWater) return;
        renderer.useDraw(PassWings);
        draw(state, f, AquaViewWorld, ranges.translucentStart, ranges.end);
        if (rays.indirect()) rays.finishRoad(renderer);
    }
    void diagnostics(const char *png) {
        water.diagnostics(renderer, png);
        if (rays.shift.p && rays.samples==1) rays.saveShift(renderer,png);
        if (rays.diagnostic()) rays.save(renderer, png);
    }
    bool encode(void *state, float dt, Resource *dst, AquaFrame &f) {
        AquaShoreDraw packet;
        if (!shore_tick(state, dt, float(renderer.w) / renderer.h, &packet, sizeof(packet)) ||
            packet.plumeCount > AquaSiltCapacity)
            return false;
        f = packet.model.frame;
        // Match Metal's texel snapping. Keep the replay camera unsnapped.
        auto &lightFrame = packet.model.frame;
        float pitch = 2.f * lightFrame.lightRight[3] / renderer.sunSize;
        lightFrame.lightRight[0] = roundf(lightFrame.lightRight[0] / pitch) * pitch;
        lightFrame.lightRight[2] = roundf(lightFrame.lightRight[2] / pitch) * pitch;
        waves.begin(renderer);
        renderer.startTiming();
        renderer.cmd->SetDescriptorHeaps(1, &renderer.srv.p);
        renderer.flow.validCache = validShoreCache(&accepted, targets.road.p != nullptr);
        pending = accepted;
        daylight.updateSky(renderer, lightFrame, pending);
        const float coverage = fminf(1.f, fmaxf(0.f, (-f.forward[1] - .18f) / .11f));
        lightFrame.focus[3] = coverage * coverage * (3.f - 2.f * coverage);
        renderer.begin(packet.model);
        if (clockSelection) recordTime = 0;
        if (selection.enabled) {
            double t = clockSelection ? now() : 0;
            selection.prepare(renderer, lightFrame);
            if (clockSelection) recordTime += now() - t;
        }
        detailMask = shoreDetails(state);
        lens.setOptics(renderer, state, detailMask);
        waves.update(renderer, wind, grid, packet);
        renderer.cmd->SetGraphicsRootDescriptorTable(gpu::draw::street, renderer.srv->GetGPUDescriptorHandleForHeapStart());
        bed.illuminate(renderer, state, packet, ranges, pending);
        drawShadow(state, lightFrame);
        drawMirror(state, lightFrame);
        waves.join(renderer, wind);
        if (waves.separate()) {
            // The street starts a fresh direct list after waiting for the grid.
            renderer.cmd->SetDescriptorHeaps(1, &renderer.srv.p);
            renderer.bindScene();
            lens.setOptics(renderer, state, detailMask);
            renderer.cmd->SetGraphicsRootConstantBufferView(gpu::draw::Contacts, wind.contacts->GetGPUVirtualAddress());
            renderer.cmd->SetGraphicsRootConstantBufferView(gpu::draw::Bed, bed.bedFrame->GetGPUVirtualAddress());
            renderer.cmd->SetGraphicsRootDescriptorTable(gpu::draw::street, renderer.srv->GetGPUDescriptorHandleForHeapStart());
        }
        drawStreet(state, f, UINT(packet.plumeCount));
        water.resolveSamples(renderer, targets.water);
        if (rays.samples && (!rays.live || renderer.tracingWater)) rays.trace(renderer, wind.plants.p);
        MeterInputs inputs = {targets.water.worldColor.p, targets.water.worldZ.p, targets.reflection.mirror.p};
        lens.photograph(renderer, targets.lens, state, planMeter(&pending, dt), dst, lightFrame.focus[2] > 0.f, inputs, grid);
        if (renderer.tracingWater && renderer.shoreDXR) rays.finishWater(renderer, wind.plants.p);
        renderer.transition(renderer.shadow.p, sample, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        if (waves.separate()) waves.fields(renderer, wind, sample, read);
        renderer.endTiming();
        if (rays.diagnostic()) rays.trace(renderer, daylight.maps[gpu::view::leavesMap].p);
        if (selection.audit) selection.copy(renderer);
        return true;
    }
    bool checkTargets(SizeTrial trial, unsigned i, unsigned frame) const {
        return checkImports(trial, i, frame, &renderer.flow) && (!frame || accepted.metered) &&
               (i || !targets.road.p) && targets.reflection.mw == (trial.w + 1) / 2 &&
               targets.lens.shafts->GetDesc().Height == (trial.h + 2) / 3 &&
               targets.water.worldColor->GetDesc().Width == trial.w;
    }
    void accept(void *state) {
        // submitAndWait() has retired all commands for this frame.
        renderer.requireIdle();
        if (rays.active() && (!rays.live || renderer.tracingWater)) rays.collect(renderer);
        if (clockSelection) printf("record_us,%.3f\n", recordTime * 1e6);
        if (selection.audit) selection.verify(renderer, state);
        advanceHistory(state);
    }
    // A successful submission fixes the order of all GPU-only history.
    // Readbacks and reuse of upload memory still require completion.
    void advanceHistory(void *state) {
        accepted = pending;
        lens.accept();
        shore_accept_view(state);
    }
};
} // namespace shore
using shore::Shore;

#include "endurance.h"
#include "flight.h"

int shore_run(void *state, const char *shader, const AquaVertex *v, size_t n, const uint32_t *ix,
              const AquaShoreRanges *ranges, const AquaShoreImages *images, const uint8_t *line,
              size_t width, size_t height,
              const uint8_t *bank, size_t bankSize, const char *path, void *rec) {
    if (!state || !shader || !v || !ix || !ranges || !images || n > UINT_MAX / sizeof(AquaVertex) ||
        ranges->foliageStart > ranges->pavementStart || ranges->pavementStart > ranges->detailsStart ||
        ranges->detailsStart > ranges->animalsStart || ranges->animalsStart > ranges->translucentStart ||
        ranges->translucentStart > ranges->end || ranges->end % 3 || ranges->translucentStart % 3 ||
        ranges->foliageStart % 3 || ranges->pavementStart % 3 || ranges->detailsStart % 3 ||
        ranges->animalsStart % 3)
        return 1;
    wchar_t duration[8] = {};
    DWORD len = GetEnvironmentVariableW(L"IGARAPE_SOAK_SECONDS", duration, 8);
    UINT seconds = 0;
    if (!path && len) {
        wchar_t *end = nullptr;
        if (len >= 8 || !(seconds = wcstoul(duration, &end, 10)) || *end || seconds > 3600)
            return 1;
    }
    bool trace = GetEnvironmentVariableW(L"IGARAPE_FRAME_LOG", nullptr, 0) > 0;
    bool check = !path && GetEnvironmentVariableW(L"IGARAPE_TEST_QUALITY", nullptr, 0);
    Host host(seconds || trace || check ? "" : path);
    const UINT requested = rec ? capture_scene_samples(rec) : 2;
    const bool high4 = rec && capture_quality_high(rec) && requested == 4;
    Shore app(*ranges, high4 ? 2 : requested);
    if (rec) {
        app.renderer.sunSize *= capture_light_scale(rec, false);
        app.bed.filmHeight *= capture_light_scale(rec, true);
        app.trialHeight = capture_mirror_height(rec);
        app.quality = capture_quality_high(rec) ? shore::Quality::High : shore::Quality::Normal;
        app.observe4K = app.trialHeight || capture_quality_normal(rec) || capture_quality_high(rec);
        app.internalHeight = capture_internal_height(rec);
        app.cull = !capture_draw_all(rec);
        app.selection.enabled = capture_gpu_cull(rec);
        app.selection.audit = capture_check_cull(rec);
        app.selection.batch = capture_cull_batch(rec);
        app.selection.dxil = capture_cull_shader(rec, &app.selection.dxilSize);
        app.worldOnly = capture_world_only(rec);
        app.clockSelection = capture_cull_clock(rec);
        app.reuse = !capture_live_road(rec);
        app.water.layers = capture_water_layers(rec);
    }
    bool profile = rec ? capture_gpu_stages(rec)
                       : seconds && GetEnvironmentVariableW(L"IGARAPE_GPU_STAGES", nullptr, 0);
    app.renderer.profileCull = profile && app.selection.enabled;
    app.renderer.profileMembranes = profile && app.observe4K;
    if (rec) {
        app.tissueMode = capture_tissue_mode(rec);
        app.scatterMode = capture_scatter_mode(rec);
        app.causticMode = capture_caustic_mode(rec);
        app.rays.samples = capture_water_samples(rec);
        app.rays.refracting = capture_refraction(rec);
        app.rays.flat = capture_flat_surface(rec);
        app.rays.sunRays = capture_sun_rays(rec);
        app.rays.giFlags = capture_indirect(rec,&app.rays.giSamples);
    }
    app.renderer.solarDisc = !rec || capture_solar_disc(rec);
    app.renderer.bankVersion = capture_bank_version(rec);
    app.renderer.movingBank = app.renderer.bankVersion >= 4;
    app.renderer.meniscus = app.renderer.bankVersion >= 5;
    app.renderer.bedMap = app.rays.refracting;
    const bool requestWater = rec ? capture_water_dxr(rec) :
        !path && !GetEnvironmentVariableW(L"IGARAPE_NO_DXR", nullptr, 0);
    app.renderer.reflected = requestWater || app.rays.samples != 0 || app.rays.roadRays();
    app.renderer.start(gpu::view::count + UINT(app.renderer.reflected), profile ? TimeCount - 1 : 0);
    if (requestWater) {
        if (shore::RayScene::supported(app.renderer)) {
            app.renderer.waterDXR = app.rays.live = true;
            app.renderer.shoreDXR = rec ? capture_shore_dxr(rec) :
                !GetEnvironmentVariableW(L"IGARAPE_NO_SHORE_DXR", nullptr, 0);
            app.rayInputs = {shader, v, UINT(n), ix};
        } else {
            // Never silently replay a DXR recording with screen-space optics.
            if (rec) fail("DXR 1.1 required for this recording (IGARAPE_NO_DXR=1 for new captures)", DXGI_ERROR_UNSUPPORTED);
            app.renderer.reflected = false;
        }
    }
    if (profile) {
        printf("passes");
        for (const char *label : frameGroupNames)
            printf(",%s", label);
        putchar('\n');
    }
    app.pipelines(shader, !path || high4);
    if (high4 && !app.water.resolve4.p)
        fail("unsupported high quality MSAA", DXGI_ERROR_UNSUPPORTED);
    if (rec) app.waves.start(app.renderer, capture_queue_mode(rec));
    app.upload(*images, {bank, bankSize}, line, width, height);
    if (app.observe4K) {
        auto allocation = [&](Resource *texture) {
            auto desc = texture->GetDesc();
            printf(",%llu,%u,%llu", desc.Width, desc.Height,
                   app.renderer.dev->GetResourceAllocationInfo(0, 1, &desc).SizeInBytes);
        };
        printf("lighting");
        allocation(app.renderer.shadow.p);
        allocation(app.bed.membranes.p);
        putchar('\n');
    }
    app.renderer.geometry(v, n * sizeof(AquaVertex), ix, ranges->end);
    app.renderer.sunImage(app.wideSun, Shore::wideWidth, Shore::wideHeight, gpu::dsv::wideSun, gpu::view::wideSun);
    if (rec && !app.rays.live) app.rays.start(app.renderer, rec, shader, v, UINT(n), ix, *ranges);
    if (app.selection.enabled) app.selection.upload(app.renderer, state, *ranges);
    printf("Asase: %zu vertices, %zu static triangles, culling %s\n", n, ranges->animalsStart / 3,
           app.cull ? "on" : "off");
    if (host.lifetimes)
        return checkLifetimes(app, state);
    if (rec && capture_flight_depth(rec))
        return flightReplay(app, state, rec, path);
    if (path && app.observe4K) {
        ReplayCrop detail{0, 0, 512, 288};
        if (capture_detail_clip(rec, &detail.x, &detail.y))
            return replay(app, state, rec, path, 3840, 2160, &detail);
        ReplayCrop rise{928, 792, 1024, 576};
        if (capture_rise_clip(rec))
            return replay(app, state, rec, path, 3840, 2160, &rise);
        ReplayCrop wires{2496, 480, 512, 224};
        return replay(app, state, rec, path, 3840, 2160, capture_mirror_clip(rec) ? &wires : nullptr);
    }
    if (path)
        return replay(app, state, rec, path, rec ? 2304 : 1600, rec ? 1296 : 900);
    if (check)
        return checkQuality(app, state);
    if (seconds)
        return endurance(app, state, seconds);
    Window<ShoreControls> window({state, shore_walking(state), app.quality, app.targets.reflection,
                                   app.renderer, app.targets.road});
    return window.run(app, host.test, trace);
}

#include "check_layout.h"
extern "C" int shore_check_shaders(const char *source) {
    auditShaders = true;
    Host host("");
    Shore app({});
    app.renderer.start(gpu::view::count);
    app.water.layers = true;
    app.pipelines(source, true);
    app.renderer.checkDraws(false);
    puts("OK,asase");
    return 0;
}

extern "C" int shore_check_packets(const char *source, const char *swapped, const char *longer) {
    Host host("");
    Renderer r(1);
    r.start();
    if (verifyPackets(r, source, true) != PacketResult::OK)
        return 1;
    if (verifyPackets(r, swapped, false) != PacketResult::Value ||
        verifyPackets(r, longer, false) != PacketResult::Layout)
        fail("negative packet checks", E_FAIL);
    puts("rejected,swapped-fields,extra-pose");
    return 0;
}
