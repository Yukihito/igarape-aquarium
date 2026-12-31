#include "host.h"
extern "C" bool specimen_playing(const void *);
struct Specimen : Renderer {
    Ref<PSO> sky, cast, solid, film;
    UINT split = 0;
    Specimen() : Renderer(4) {}
    void pipelines(const char *source) {
        signature();
        Ref<ID3DBlob> vs, ps;
        D3D12_GRAPHICS_PIPELINE_STATE_DESC d = {};
        d.pRootSignature = root.p;
        d.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID;
        d.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
        d.RasterizerState.DepthClipEnable = TRUE;
        d.SampleMask = UINT_MAX;
        d.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
        d.DSVFormat = depth;
        d.DepthStencilState.DepthFunc = D3D12_COMPARISON_FUNC_LESS_EQUAL;
        auto &blend = d.BlendState.RenderTarget[0];
        blend.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
        auto make = [&](Ref<PSO> &pipeline, const char *v, const char *p) {
            compile(source, v, "vs_5_0", vs);
            d.VS = {vs->GetBufferPointer(), vs->GetBufferSize()};
            if (p) {
                compile(source, p, "ps_5_0", ps);
                d.PS = {ps->GetBufferPointer(), ps->GetBufferSize()};
            } else
                d.PS = {};
            CHECK(dev->CreateGraphicsPipelineState(&d, IID_PPV_ARGS(pipeline.put())));
        };
        d.NumRenderTargets = 1;
        d.RTVFormats[0] = screen;
        d.SampleDesc.Count = 4;
        make(sky, "fullScreen", "specimenBackdrop");
        d.InputLayout = {layout, 8};
        d.DepthStencilState.DepthEnable = TRUE;
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
        make(solid, "specimenVertex", "specimenFragment");
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ZERO;
        blend.BlendEnable = TRUE;
        blend.SrcBlend = D3D12_BLEND_SRC_ALPHA;
        blend.SrcBlendAlpha = D3D12_BLEND_ONE;
        blend.DestBlend = blend.DestBlendAlpha = D3D12_BLEND_INV_SRC_ALPHA;
        blend.BlendOp = blend.BlendOpAlpha = D3D12_BLEND_OP_ADD;
        CHECK(dev->CreateGraphicsPipelineState(&d, IID_PPV_ARGS(film.put())));
        blend.BlendEnable = FALSE;
        d.DepthStencilState.DepthWriteMask = D3D12_DEPTH_WRITE_MASK_ALL;
        d.NumRenderTargets = 0;
        d.RTVFormats[0] = DXGI_FORMAT_UNKNOWN;
        d.SampleDesc.Count = 1;
        make(cast, "specimenShadow", nullptr);
    }
    void render(const AquaModelDraw &draw, Resource *dst) {
        startTiming();
        begin(draw);
        auto light = slot(dsv.p, gpu::dsv::shadow), view = slot(dsv.p, gpu::dsv::world), rt = slot(rtv.p, gpu::rtv::world);
        viewport(shadowSize, shadowSize);
        cmd->OMSetRenderTargets(0, nullptr, FALSE, &light);
        cmd->ClearDepthStencilView(light, D3D12_CLEAR_FLAG_DEPTH, 1, 0, 0, nullptr);
        cmd->SetPipelineState(cast.p);
        cmd->DrawIndexedInstanced(split, 1, 0, 0, 0);
        transition(shadow.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        viewport(w, h);
        cmd->OMSetRenderTargets(1, &rt, FALSE, &view);
        cmd->ClearDepthStencilView(view, D3D12_CLEAR_FLAG_DEPTH, 1, 0, 0, nullptr);
        cmd->SetDescriptorHeaps(1, &srv.p);
        cmd->SetGraphicsRootDescriptorTable(gpu::specimen::exhibit, srv->GetGPUDescriptorHandleForHeapStart());
        cmd->SetPipelineState(sky.p);
        cmd->DrawInstanced(3, 1, 0, 0);
        cmd->SetPipelineState(solid.p);
        cmd->DrawIndexedInstanced(split, 1, 0, 0, 0);
        cmd->SetPipelineState(film.p);
        cmd->DrawIndexedInstanced(end - split, 1, split, 0, 0);
        transition(shadow.p, D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_DEPTH_WRITE);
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
    puts("OK,specimen");
    return 0;
}
