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
    Ref<PSO> sky, cast, leafCast, world, leaves, body, fins, animalCast;
    Ref<PSO> roadLive, roadBake, roadLit;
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
        D3D12_GRAPHICS_PIPELINE_STATE_DESC d = {};
        d.pRootSignature = root.p;
        d.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID;
        d.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
        d.RasterizerState.DepthClipEnable = TRUE;
        d.SampleMask = UINT_MAX;
        d.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        d.DSVFormat = depth;
        d.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_GREATER_EQUAL;
        d.BlendState.RenderTarget[0].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
        d.NumRenderTargets = 1;
        d.RTVFormats[0] = scene;
        d.SampleDesc.Count = samples;
        auto make = [&](Ref<PSO> &obj, const char *vertexName, const char *fragmentName) {
            Ref<ID3DBlob> v, p;
            compile(source, vertexName, "vs_5_0", v);
            d.VS = {v->GetBufferPointer(), v->GetBufferSize()};
            if (fragmentName) {
                compile(source, fragmentName, "ps_5_0", p);
                d.PS = {p->GetBufferPointer(), p->GetBufferSize()};
            } else
                d.PS = {};
            CHECK(dev->CreateGraphicsPipelineState(&d, IID_PPV_ARGS(obj.put())));
        };
        make(sky, "fullScreen", "daylight");
        d.InputLayout = {layout, 8};
        d.DepthStencilState.DepthEnable = TRUE;
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
        d.SampleDesc.Count = mirrorSamples;
        make(streetMirror, "reflectedStreet", "surfaceMirror");
        make(leavesMirror, "reflectedStreet", "leafMirror");
        d.SampleDesc.Count = samples;
        make(world, "street", "surface");
        make(roadLive, "street", "liveRoad");
        make(roadBake, "street", "bakeRoad");
        make(roadLit, "street", "litRoad");
        make(leaves, "street", "leafWorld");
        make(body, "creature", "shell");
        auto &blend = d.BlendState.RenderTarget[0];
        blend.BlendEnable = TRUE;
        blend.SrcBlend = D3D12_BLEND_SRC_ALPHA;
        blend.DestBlend = D3D12_BLEND_INV_SRC_ALPHA;
        blend.BlendOp = blend.BlendOpAlpha = D3D12_BLEND_OP_ADD;
        blend.SrcBlendAlpha = D3D12_BLEND_ZERO;
        blend.DestBlendAlpha = D3D12_BLEND_ONE;
        // Translucent blades must preserve the bottom's signed height and Z.
        blend.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_RED | D3D12_COLOR_WRITE_ENABLE_GREEN |
                                      D3D12_COLOR_WRITE_ENABLE_BLUE;
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
        make(fins, "creature", "shell");
        d.InputLayout = {};
        make(sediment, "siltVertex", "siltFragment");
        d.SampleDesc.Count = 1;
        d.DepthStencilState = {};
        d.DSVFormat = DXGI_FORMAT_UNKNOWN;
        blend.SrcBlend = blend.DestBlend = D3D12_BLEND_ONE;
        d.RTVFormats[0] = printFormat;
        make(prints, "printVertex", "printRelief");
        d.InputLayout = {layout, 8};
        d.RTVFormats[0] = filmFormat;
        make(film, "membraneVertex", "membraneDepth");
        d.DSVFormat = depth;
        d.DepthStencilState.DepthEnable = TRUE;
        blend.BlendEnable = FALSE;
        blend.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
        d.NumRenderTargets = 0;
        d.RTVFormats[0] = DXGI_FORMAT_UNKNOWN;
        d.SampleDesc.Count = 1;
        d.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
        make(cast, "sun", nullptr);
        make(leafCast, "sun", "cutout");
        make(animalCast, "creatureSun", nullptr);
        d.NumRenderTargets = 1;
        d.RTVFormats[0] = screen;
        d.InputLayout = {};
        d.DSVFormat = DXGI_FORMAT_UNKNOWN;
        d.DepthStencilState = {};
        make(develop, "fullScreen", "develop");
        make(compose, "fullScreen", "water");
        if (layers) {
            make(dry, "fullScreen", "beforeWater");
            make(column, "fullScreen", "columnView");
            make(distance, "fullScreen", "distanceView");
        }
        d.RTVFormats[0] = DXGI_FORMAT_R16G16_FLOAT;
        make(scatter, "fullScreen", "shafts");
        d.RTVFormats[0] = scene;
        make(highlights, "fullScreen", "extractSun");
        make(negative, "fullScreen", "water");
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
            dev->CreateRenderTargetView(road.p, nullptr, slot(rtv.p, gpu::rtv::road));
            dev->CreateShaderResourceView(road.p, nullptr, slot(srv.p, gpu::view::savedRoad));
        }
        transition(road.p, sample, D3D12_RESOURCE_STATE_RENDER_TARGET);
        auto rt = slot(rtv.p, gpu::rtv::road), camera = slot(dsv.p, gpu::dsv::world);
        cmd->OMSetRenderTargets(1, &rt, FALSE, &camera);
        cmd->ClearDepthStencilView(camera, D3D12_CLEAR_FLAG_DEPTH, 0, 0, 0, nullptr);
        cmd->SetPipelineState(roadBake.p);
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
        auto light = slot(dsv.p, gpu::dsv::shadow), camera = slot(dsv.p, gpu::dsv::world), rt = slot(rtv.p, gpu::rtv::world);
        viewport(shadowSize, shadowSize);
        cmd->OMSetRenderTargets(0, nullptr, FALSE, &light);
        cmd->ClearDepthStencilView(light, D3D12_CLEAR_FLAG_DEPTH, 1, 0, 0, nullptr);
        cmd->SetPipelineState(cast.p);
        draw(state, lightFrame, AquaViewShadow, 0, ranges.foliageStart);
        draw(state, lightFrame, AquaViewShadow, ranges.detailsStart, ranges.animalsStart);
        cmd->SetPipelineState(animalCast.p);
        draw(state, lightFrame, AquaViewShadow, ranges.animalsStart, ranges.end);
        cmd->SetPipelineState(leafCast.p);
        draw(state, lightFrame, AquaViewShadow, ranges.foliageStart, ranges.pavementStart);
        transition(shadow.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        checkpoint(Shadow);
        // The mirrored view has its own frustum and a clip plane at y=0.
        // Resolve against clear black to keep partial coverage of thin wires.
        viewport(mw, mh);
        auto reflection = slot(rtv.p, gpu::rtv::mirror), mirrorZ = slot(dsv.p, gpu::dsv::mirror);
        cmd->OMSetRenderTargets(1, &reflection, FALSE, &mirrorZ);
        const float black[4] = {};
        cmd->ClearRenderTargetView(reflection, black, 0, nullptr);
        cmd->ClearDepthStencilView(mirrorZ, D3D12_CLEAR_FLAG_DEPTH, 0, 0, 0, nullptr);
        cmd->SetPipelineState(streetMirror.p);
        draw(state, lightFrame, AquaViewMirror, 0, ranges.foliageStart);
        cmd->SetPipelineState(leavesMirror.p);
        draw(state, lightFrame, AquaViewMirror, ranges.foliageStart, ranges.pavementStart);
        finishMirror();
        checkpoint(Reflection);
        viewport(w, h);
        const bool ready = still >= cacheAfter;
        const bool useRoad = prepareRoad(state, f);
        roadReused = ready && useRoad;
        checkpoint(Bake);
        cmd->OMSetRenderTargets(1, &rt, FALSE, &camera);
        cmd->ClearDepthStencilView(camera, D3D12_CLEAR_FLAG_DEPTH, 0, 0, 0, nullptr);
        cmd->SetPipelineState(sky.p);
        cmd->DrawInstanced(3, 1, 0, 0);
        cmd->SetPipelineState(world.p);
        draw(state, f, AquaViewWorld, 0, ranges.foliageStart);
        checkpoint(Street);
        cmd->SetPipelineState(useRoad ? roadLit.p : roadLive.p);
        draw(state, f, AquaViewWorld, ranges.pavementStart, ranges.detailsStart);
        checkpoint(Pavement);
        cmd->SetPipelineState(world.p);
        draw(state, f, AquaViewWorld, ranges.detailsStart, ranges.animalsStart);
        cmd->SetPipelineState(body.p);
        draw(state, f, AquaViewWorld, ranges.animalsStart, ranges.translucentStart);
        cmd->SetPipelineState(leaves.p);
        draw(state, f, AquaViewWorld, ranges.foliageStart, ranges.pavementStart);
        drawSediment(UINT(packet.plumeCount));
        cmd->SetPipelineState(fins.p);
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
