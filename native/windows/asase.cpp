#include "host.h"
#include <math.h>
#include "shore_actions.h"
#include "window.h"
extern "C" bool shore_walking(const void *);
#include "shore_controls.h"

// Geometry study. The street uses reversed Z. The sun map keeps near=0.
struct Shore : Renderer {
    Ref<PSO> sky, cast, leafCast, world, leaves;
    AquaShoreRanges ranges;
    bool cull;
    Shore(const AquaShoreRanges &spans)
        : Renderer(2), ranges(spans), cull(!GetEnvironmentVariableW(L"IGARAPE_DRAW_ALL", nullptr, 0)) {}
    void pipelines(const char *source) {
        signature();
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
        d.RTVFormats[0] = screen;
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
        make(sky, "backdrop", "daylight");
        d.InputLayout = {layout, 8};
        d.DepthStencilState.DepthEnable = TRUE;
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
        make(world, "street", "surface");
        make(leaves, "street", "foliage");
        d.NumRenderTargets = 0;
        d.RTVFormats[0] = DXGI_FORMAT_UNKNOWN;
        d.SampleDesc.Count = 1;
        d.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
        make(cast, "sun", nullptr);
        make(leafCast, "sun", "cutout");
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
        cmd->SetPipelineState(leaves.p);
        draw(state, f, AquaViewWorld, ranges.foliageStart, ranges.pavementStart);
        transition(shadow.p, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE);
        finish(dst);
        return true;
    }
    void accept(void *state) { shore_accept_view(state); }
};

int shore_run(void *state, const char *shader, const AquaVertex *v, size_t n, const uint32_t *ix,
              const AquaShoreRanges *ranges, const AquaShoreImages *images, const uint8_t *, size_t, size_t,
              const uint8_t *, size_t, const char *path, void *rec) {
    if (!state || !shader || !v || !ix || !ranges || !images || n > UINT_MAX / sizeof(AquaVertex) ||
        ranges->foliageStart > ranges->pavementStart || ranges->pavementStart > ranges->detailsStart ||
        ranges->detailsStart > ranges->animalsStart || ranges->animalsStart > ranges->end ||
        ranges->foliageStart % 3 || ranges->pavementStart % 3 || ranges->detailsStart % 3 ||
        ranges->animalsStart % 3)
        return 1;
    Host host(path);
    Shore r(*ranges);
    r.start();
    r.pipelines(shader);
    r.textures(images->sprigs);
    r.geometry(v, n * sizeof(AquaVertex), ix, ranges->animalsStart);
    printf("Asase: %zu vertices, %zu static triangles, culling %s\n", n, ranges->animalsStart / 3,
           r.cull ? "on" : "off");
    if (path)
        return replay(r, state, rec, path, rec ? 2304 : 1600, rec ? 1296 : 900);
    Window<ShoreControls> window({state, shore_walking(state)});
    return window.run(r, host.test);
}
