#include "host.h"
#include <math.h>
#include "shore_actions.h"
#include "window.h"
#include "packets.h"
#include "water.h"
#include "daylight.h"
#include "ripples.h"
#include "bed.h"
#include "lens.h"
extern "C" bool shore_walking(const void *);
#include "shore_controls.h"

// The street uses reversed Z. The sun map keeps near=0.
struct Shore : Lens {
    Ref<Resource> road;
    AquaFrame last = {};
    static constexpr UINT cacheAfter = 8;
    UINT still = 0;
    bool reuse = !GetEnvironmentVariableW(L"IGARAPE_LIVE_ROAD", nullptr, 0);
    AquaShoreRanges ranges;
    bool cull;
    Shore(const AquaShoreRanges &spans)
        : ranges(spans), cull(!GetEnvironmentVariableW(L"IGARAPE_DRAW_ALL", nullptr, 0)) {}
    void pipelines(const char *source) {
        mirrorSamples = 4;
        const DXGI_FORMAT formats[] = {scene, depth};
        for (auto format : formats) {
            D3D12_FEATURE_DATA_MULTISAMPLE_QUALITY_LEVELS info = {format, 4};
            CHECK(dev->CheckFeatureSupport(D3D12_FEATURE_MULTISAMPLE_QUALITY_LEVELS, &info, sizeof(info)));
            if (!info.NumQualityLevels)
                mirrorSamples = 2;
        }
        signature(true);
        windPipelines(source);
        bakePipelines(source);
        waterPipelines(source);
        meterPipeline(source);
        static const DrawProgram programs[] = {
            {PassSky,            "fullScreen",       "daylight"},
            {PassMirror,         "reflectedStreet",  "surfaceMirror"},
            {PassLeafMirror,     "reflectedStreet",  "leafMirror"},
            {PassWorld,          "street",           "surface"},
            {PassLiveRoad,       "street",           "liveRoad"},
            {PassBakeRoad,       "street",           "bakeRoad"},
            {PassLitRoad,        "street",           "litRoad"},
            {PassLeafWorld,      "street",           "leafWorld"},
            {PassBody,           "creature",         "shell"},
            {PassWings,          "creature",         "shell"},
            {PassSediment,       "siltVertex",       "siltFragment"},
            {PassFootprints,     "printVertex",      "printRelief"},
            {PassMembranes,      "membraneVertex",   "membraneDepth"},
            {PassSun,            "sun",              nullptr},
            {PassLeafSun,        "sun",              "cutout"},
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
        makeDraws(source, programs, layers);
    }
    void draw(void *state, const AquaFrame &f, AquaView view, size_t start, size_t stop) {
        if (!cull) {
            cmd->DrawIndexedInstanced(UINT(stop - start), 1, UINT(start), 0, 0);
            return;
        }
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
            cmd->DrawIndexedInstanced(UINT(span[1] - span[0]), 1, UINT(span[0]), 0, 0);
            cursor = span[1];
        }
    }
    void resize(UINT width, UINT height, HWND hwnd = nullptr) {
        if (width == w && height == h)
            return;
        Water::resize(width, height, hwnd);
        resizeMirror();
        resizeLens();
        still = 0;
        road.reset();
        // Bind a null MSAA view until the first stationary frame.
        D3D12_SHADER_RESOURCE_VIEW_DESC sd = {};
        sd.Format = scene;
        sd.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2DMS;
        sd.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
        dev->CreateShaderResourceView(nullptr, &sd, slot(srv.p, gpu::view::savedRoad));
    }
    // Cache only pavement colour. Every visible pixel still receives
    // the current shadow and illumination on every frame.
    bool prepareRoad(void *state, const AquaFrame &f) {
        if (!reuse || f.forward[1] > f.upTan[3] ||
            memcmp(last.eyeTime, f.eyeTime, 3 * sizeof(float)) ||
            memcmp(last.forward, f.forward, sizeof(f.forward)) ||
            memcmp(last.upTan, f.upTan, sizeof(f.upTan)) ||
            memcmp(last.rightAspect, f.rightAspect, sizeof(f.rightAspect)) ||
            memcmp(last.light, f.light, 3 * sizeof(float))) {
            last = f;
            still = 0;
            return false;
        }
        if (still >= cacheAfter)
            return true;
        if (++still < cacheAfter)
            return false;
        if (!road.p) {
            image(road, w, h, scene, samples, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, sample);
            dev->CreateRenderTargetView(road.p, nullptr, slot(rtv.p, colorSlot(TargetRoad)));
            dev->CreateShaderResourceView(road.p, nullptr, slot(srv.p, gpu::view::savedRoad));
        }
        transition(road.p, sample, D3D12_RESOURCE_STATE_RENDER_TARGET);
        beginTarget(PassBakeRoad);
        useDraw(PassBakeRoad);
        draw(state, f, AquaViewWorld, ranges.pavementStart, ranges.detailsStart);
        transition(road.p, D3D12_RESOURCE_STATE_RENDER_TARGET, sample);
        return true;
    }
    enum Stage : UINT { Preparation = 1, Shadow, Reflection, Bake, Street, Pavement, Detail, Resolve };
    bool encode(void *state, float dt, Resource *dst, AquaFrame &f) {
        AquaShoreDraw packet;
        if (!shore_tick(state, dt, float(w) / h, &packet, sizeof(packet)) || packet.plumeCount > AquaSiltCapacity)
            return false;
        f = packet.model.frame;
        // Match Metal's texel snapping. Keep the replay camera unsnapped.
        auto &lightFrame = packet.model.frame;
        float pitch = 2.f * lightFrame.lightRight[3] / shadowSize;
        lightFrame.lightRight[0] = roundf(lightFrame.lightRight[0] / pitch) * pitch;
        lightFrame.lightRight[2] = roundf(lightFrame.lightRight[2] / pitch) * pitch;
        startTiming();
        cmd->SetDescriptorHeaps(1, &srv.p);
        updateSky(lightFrame);
        const float coverage = fminf(1.f, fmaxf(0.f, (-f.forward[1] - .18f) / .11f));
        lightFrame.focus[3] = coverage * coverage * (3.f - 2.f * coverage);
        begin(packet.model);
        setOptics(state);
        updateWind(packet);
        cmd->SetGraphicsRootDescriptorTable(gpu::draw::street, srv->GetGPUDescriptorHandleForHeapStart());
        illuminateBed(state, packet, ranges);
        checkpoint(Preparation);
        viewport(shadowSize, shadowSize);
        beginTarget(PassSun);
        useDraw(PassSun);
        draw(state, lightFrame, AquaViewShadow, 0, ranges.foliageStart);
        draw(state, lightFrame, AquaViewShadow, ranges.detailsStart, ranges.animalsStart);
        useDraw(PassAnimalShadow);
        draw(state, lightFrame, AquaViewShadow, ranges.animalsStart, ranges.end);
        useDraw(PassLeafSun);
        draw(state, lightFrame, AquaViewShadow, ranges.foliageStart, ranges.pavementStart);
        transition(shadow.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        checkpoint(Shadow);
        // The mirrored view has its own frustum and a clip plane at y=0.
        // Resolve against clear black to keep partial coverage of thin wires.
        viewport(mw, mh);
        beginTarget(PassMirror, true);
        useDraw(PassMirror);
        draw(state, lightFrame, AquaViewMirror, 0, ranges.foliageStart);
        useDraw(PassLeafMirror);
        draw(state, lightFrame, AquaViewMirror, ranges.foliageStart, ranges.pavementStart);
        finishMirror();
        checkpoint(Reflection);
        viewport(w, h);
        const bool ready = still >= cacheAfter;
        const bool useRoad = prepareRoad(state, f);
        roadReused = ready && useRoad;
        checkpoint(Bake);
        beginTarget(PassSky);
        useDraw(PassSky);
        cmd->DrawInstanced(3, 1, 0, 0);
        useDraw(PassWorld);
        draw(state, f, AquaViewWorld, 0, ranges.foliageStart);
        checkpoint(Street);
        useDraw(useRoad ? PassLitRoad : PassLiveRoad);
        draw(state, f, AquaViewWorld, ranges.pavementStart, ranges.detailsStart);
        checkpoint(Pavement);
        useDraw(PassWorld);
        draw(state, f, AquaViewWorld, ranges.detailsStart, ranges.animalsStart);
        useDraw(PassBody);
        draw(state, f, AquaViewWorld, ranges.animalsStart, ranges.translucentStart);
        useDraw(PassLeafWorld);
        draw(state, f, AquaViewWorld, ranges.foliageStart, ranges.pavementStart);
        drawSediment(UINT(packet.plumeCount));
        useDraw(PassWings);
        draw(state, f, AquaViewWorld, ranges.translucentStart, ranges.end);
        checkpoint(Detail);
        resolveSamples();
        checkpoint(Resolve);
        photograph(state, dt, dst, lightFrame.focus[2] > 0.f);
        transition(shadow.p, sample, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        endTiming();
        return true;
    }
    void accept(void *state) {
        acceptEye();
        printTick = pendingTick;
        shore_accept_view(state);
    }
};

#include "endurance.h"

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
    Host host(seconds || trace ? "" : path);
    Shore r(*ranges);
    bool profile = (rec || seconds) && GetEnvironmentVariableW(L"IGARAPE_GPU_STAGES", nullptr, 0);
    r.start(gpu::view::count, profile ? Shore::Resolve : 0);
    if (profile)
        puts("passes,prepare,shadow,mirror,bake,street,pavement,detail,resolve,film");
    r.pipelines(shader);
    r.landscape(*images, {bank, bankSize});
    r.shoreline(line, width, height);
    r.bedResources(images->probes);
    r.geometry(v, n * sizeof(AquaVertex), ix, ranges->end);
    printf("Asase: %zu vertices, %zu static triangles, culling %s\n", n, ranges->animalsStart / 3,
           r.cull ? "on" : "off");
    if (path)
        return replay(r, state, rec, path, rec ? 2304 : 1600, rec ? 1296 : 900);
    if (seconds)
        return endurance(r, state, seconds);
    Window<ShoreControls> window({state, shore_walking(state), &r.detailMask});
    return window.run(r, host.test, trace);
}

#include "check_layout.h"
extern "C" int shore_check_shaders(const char *source) {
    auditShaders = true;
    Host host("");
    Shore r({});
    r.start(gpu::view::count);
    r.layers = true;
    r.pipelines(source);
    r.checkDraws(false);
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
