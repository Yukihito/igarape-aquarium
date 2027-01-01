#pragma once
#include "shore_formats.h"

namespace shore {
// Camera pass writes display-like RGB and signed height, never opacity.
// Keep MSAA colour + reversed depth readable until both resolves complete.
struct WaterTargets {
    Ref<Resource> worldColor, worldZ;
};
struct Water {
    Ref<ID3D12RootSignature> resolveRoot;
    Ref<PSO> resolve, resolve4;
    bool layers = GetEnvironmentVariableW(L"IGARAPE_WATER_LAYERS", nullptr, 0) > 0;
    void pipelines(Renderer &r, const char *source) {
        D3D12_ROOT_PARAMETER params[gpu::resolve::count] = {};
        gpu::resolve::setup(params);
        D3D12_ROOT_SIGNATURE_DESC desc = {gpu::resolve::count, params};
        Ref<ID3DBlob> bytes;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, bytes.put(), nullptr));
        CHECK(r.dev->CreateRootSignature(0, bytes->GetBufferPointer(), bytes->GetBufferSize(),
                                       IID_PPV_ARGS(resolveRoot.put())));
        r.computePipeline(source, resolveRoot.p, resolve, "resolveStreet");
    }
    void bindSamples(Renderer &r) {
        D3D12_SHADER_RESOURCE_VIEW_DESC read = {};
        read.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2DMS;
        read.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
        read.Format = scene;
        r.dev->CreateShaderResourceView(r.targets.color.p, &read, r.slot(r.srv.p, gpu::view::colorSamples));
        read.Format = DXGI_FORMAT_R32_FLOAT;
        r.dev->CreateShaderResourceView(r.targets.z.p, &read, r.slot(r.srv.p, gpu::view::zSamples));
    }
    void resize(Renderer &r, WaterTargets &images) {
        bindSamples(r);
        auto target = [&](Ref<Resource> &obj, DXGI_FORMAT format, UINT input, UINT output) {
            r.image(obj, r.w, r.h, format, 1, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                  D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
            r.dev->CreateUnorderedAccessView(obj.p, nullptr, nullptr, r.slot(r.srv.p, output));
            r.dev->CreateShaderResourceView(obj.p, nullptr, r.slot(r.srv.p, input));
        };
        target(images.worldColor, scene, gpu::view::sceneColor, gpu::view::sceneOut);
        target(images.worldZ, DXGI_FORMAT_R32_FLOAT, gpu::view::sceneZ, gpu::view::nearestOut);
    }
    void resolveSamples(Renderer &r, const WaterTargets &images) {
        r.recordStep(StepResolve);
        r.endTarget();
        r.transition(r.targets.color.p, D3D12_RESOURCE_STATE_RENDER_TARGET, read);
        r.transition(r.targets.z.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, read);
        r.transition(images.worldColor.p, sample, write);
        r.transition(images.worldZ.p, sample, write);
        r.cmd->SetComputeRootSignature(resolveRoot.p);
        r.bind(gpu::resolve::samples, gpu::base::samples);
        r.cmd->SetPipelineState(r.samples == 4 && resolve4.p ? resolve4.p : resolve.p);
        r.cmd->Dispatch((r.w + 7) / 8, (r.h + 7) / 8, 1);
        r.transition(images.worldColor.p, write, sample);
        r.transition(images.worldZ.p, write, sample);
        r.transition(r.targets.color.p, read, D3D12_RESOURCE_STATE_RENDER_TARGET);
        r.transition(r.targets.z.p, read, D3D12_RESOURCE_STATE_DEPTH_WRITE);
    }
    // Extra views use the same submitted frame. No tick, no presentation,
    // no overwrite of the GPU timestamps used by --observe.
    void diagnostics(Renderer &r, const char *png) {
        if (!layers)
            return;
        auto output = [&](DrawPass pass, const char *suffix) {
            r.cmd->SetDescriptorHeaps(1, &r.srv.p);
            r.cmd->SetGraphicsRootSignature(r.root.p);
            r.cmd->SetGraphicsRootConstantBufferView(gpu::draw::Model, r.model->GetGPUVirtualAddress());
            r.cmd->SetGraphicsRootDescriptorTable(gpu::draw::street, r.srv->GetGPUDescriptorHandleForHeapStart());
            r.cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            r.viewport(r.w, r.h);
            r.display(r.targets.result.p, pass);
            r.copy();
            r.submitAndWait();
            char file[32768];
            int n = snprintf(file, sizeof(file), "%s.%s.png", png, suffix);
            if (n < 0 || size_t(n) >= sizeof(file))
                fail("water output path", E_INVALIDARG);
            r.save(file);
        };
        output(PassDry, "before");
        output(PassColumn, "water");
        output(PassDistance, "distance");
    }
};
} // namespace shore
