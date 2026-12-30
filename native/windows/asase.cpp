#include "host.h"
#include <math.h>
#include "shore_actions.h"
#include "window.h"
#include "water.h"
extern "C" bool shore_walking(const void *);
#include "shore_controls.h"

// The street uses reversed Z. The sun map keeps near=0.
struct Shore : Water {
    Ref<PSO> sky, cast, leafCast, world, leaves, body, fins, animalCast;
    Ref<Resource> sprigs, sand, asphalt;
    AquaShoreRanges ranges;
    bool cull;
    Shore(const AquaShoreRanges &spans)
        : ranges(spans), cull(!GetEnvironmentVariableW(L"IGARAPE_DRAW_ALL", nullptr, 0)) {}
    void pipelines(const char *source) {
        signature(multisample);
        waterPipelines(source);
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
        make(world, "street", "surface");
        make(leaves, "street", "foliage");
        make(body, "swimmer", "shell");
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
        make(fins, "swimmer", "shell");
        blend.BlendEnable = FALSE;
        blend.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
        d.NumRenderTargets = 0;
        d.RTVFormats[0] = DXGI_FORMAT_UNKNOWN;
        d.SampleDesc.Count = 1;
        d.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
        make(cast, "sun", nullptr);
        make(leafCast, "sun", "cutout");
        make(animalCast, "swimmerSun", nullptr);
        d.NumRenderTargets = 1;
        d.RTVFormats[0] = screen;
        d.InputLayout = {};
        d.DSVFormat = DXGI_FORMAT_UNKNOWN;
        d.DepthStencilState = {};
        make(compose, "fullScreen", "water");
        if (layers) {
            make(dry, "fullScreen", "beforeWater");
            make(column, "fullScreen", "columnView");
            make(distance, "fullScreen", "distanceView");
        }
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
    bool encode(void *state, float dt, Resource *dst, AquaFrame &f) {
        AquaShoreDraw packet;
        if (!shore_tick(state, dt, float(w) / h, &packet, sizeof(packet)))
            return false;
        f = packet.model.frame;
        // Match Metal's texel snapping. Keep the replay camera unsnapped.
        auto &lightFrame = packet.model.frame;
        float pitch = 2.f * lightFrame.lightRight[3] / shadowSize;
        lightFrame.lightRight[0] = roundf(lightFrame.lightRight[0] / pitch) * pitch;
        lightFrame.lightRight[2] = roundf(lightFrame.lightRight[2] / pitch) * pitch;
        begin(packet.model);
        cmd->SetDescriptorHeaps(1, &srv.p);
        cmd->SetGraphicsRootDescriptorTable(1, srv->GetGPUDescriptorHandleForHeapStart());
        auto light = slot(dsv.p), camera = slot(dsv.p, 1), rt = slot(rtv.p);
        viewport(shadowSize, shadowSize);
        cmd->OMSetRenderTargets(0, nullptr, FALSE, &light);
        cmd->ClearDepthStencilView(light, D3D12_CLEAR_FLAG_DEPTH, 1, 0, 0, nullptr);
        cmd->SetPipelineState(cast.p);
        draw(state, lightFrame, AquaViewShadow, 0, ranges.foliageStart);
        draw(state, lightFrame, AquaViewShadow, ranges.detailsStart, ranges.animalsStart);
        cmd->SetPipelineState(animalCast.p);
        draw(state, lightFrame, AquaViewShadow, ranges.animalsStart, ranges.translucentStart);
        cmd->SetPipelineState(leafCast.p);
        draw(state, lightFrame, AquaViewShadow, ranges.foliageStart, ranges.pavementStart);
        transition(shadow.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        viewport(w, h);
        cmd->OMSetRenderTargets(1, &rt, FALSE, &camera);
        cmd->ClearDepthStencilView(camera, D3D12_CLEAR_FLAG_DEPTH, 0, 0, 0, nullptr);
        cmd->SetPipelineState(sky.p);
        cmd->DrawInstanced(3, 1, 0, 0);
        cmd->SetPipelineState(world.p);
        draw(state, f, AquaViewWorld, 0, ranges.foliageStart);
        draw(state, f, AquaViewWorld, ranges.pavementStart, ranges.animalsStart);
        cmd->SetPipelineState(body.p);
        draw(state, f, AquaViewWorld, ranges.animalsStart, ranges.translucentStart);
        cmd->SetPipelineState(leaves.p);
        draw(state, f, AquaViewWorld, ranges.foliageStart, ranges.pavementStart);
        cmd->SetPipelineState(fins.p);
        draw(state, f, AquaViewWorld, ranges.translucentStart, ranges.end);
        transition(shadow.p, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        resolveSamples();
        display(dst, compose.p);
        endTiming();
        return true;
    }
    void accept(void *state) { shore_accept_view(state); }
};

int shore_run(void *state, const char *shader, const AquaVertex *v, size_t n, const uint32_t *ix,
              const AquaShoreRanges *ranges, const AquaShoreImages *images, const uint8_t *, size_t, size_t,
              const uint8_t *, size_t, const char *path, void *rec) {
    if (!state || !shader || !v || !ix || !ranges || !images || n > UINT_MAX / sizeof(AquaVertex) ||
        ranges->foliageStart > ranges->pavementStart || ranges->pavementStart > ranges->detailsStart ||
        ranges->detailsStart > ranges->animalsStart || ranges->animalsStart > ranges->translucentStart ||
        ranges->translucentStart > ranges->end || ranges->end % 3 || ranges->translucentStart % 3 ||
        ranges->foliageStart % 3 || ranges->pavementStart % 3 || ranges->detailsStart % 3 ||
        ranges->animalsStart % 3)
        return 1;
    Host host(path);
    Shore r(*ranges);
    r.start(Water::descriptors);
    r.pipelines(shader);
    r.textures(images->cuticle);
    r.texture(images->sprigs, r.sprigs, 2);
    r.texture(images->silt, r.sand, 3);
    r.texture(images->asphalt, r.asphalt, 4);
    r.geometry(v, n * sizeof(AquaVertex), ix, ranges->end);
    printf("Asase: %zu vertices, %zu static triangles, culling %s\n", n, ranges->animalsStart / 3,
           r.cull ? "on" : "off");
    if (path)
        return replay(r, state, rec, path, rec ? 2304 : 1600, rec ? 1296 : 900);
    Window<ShoreControls> window({state, shore_walking(state)});
    return window.run(r, host.test);
}
