#pragma once
#include "grid.h"
#include "../shore_history.h"
#include "shore_actions.h"

namespace shore {
// World and reflection are resolved before metering. Keep the history
// across a resize and only advance it on the same boundary as the camera.
struct MeterInputs {
    Resource *color, *depth, *mirror;
};

struct LensTargets {
    Ref<Resource> shafts, filmImage;
};

struct Lens {
    static constexpr UINT sunSize = 256, sunLevels = gpu::view::sunLevels;
    Ref<Resource> glow, history;
    Ref<ID3D12RootSignature> meterRoot;
    Ref<PSO> meter;
    UINT readPair = 0;
    static constexpr State target = D3D12_RESOURCE_STATE_RENDER_TARGET;

    void pipelines(Renderer &r, const char *source, const Grid &grid) {
        D3D12_ROOT_PARAMETER params[gpu::meter::count] = {};
        gpu::meter::setup(params);
        D3D12_STATIC_SAMPLER_DESC samplers[2] = {};
        for (UINT i = 0; i < 2; i++) {
            auto &s = samplers[i];
            s.Filter = i ? D3D12_FILTER_MIN_MAG_MIP_POINT : D3D12_FILTER_MIN_MAG_MIP_LINEAR;
            s.AddressU = s.AddressV = s.AddressW = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
            s.MaxLOD = D3D12_FLOAT32_MAX;
            s.ShaderRegister = i ? gpu::reg::nearestLens : gpu::reg::waterSampler;
        }
        D3D12_ROOT_SIGNATURE_DESC desc = {gpu::meter::count, params, 2, samplers};
        Ref<ID3DBlob> bytes;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, bytes.put(), nullptr));
        CHECK(r.dev->CreateRootSignature(0, bytes->GetBufferPointer(), bytes->GetBufferSize(),
                                       IID_PPV_ARGS(meterRoot.put())));
        r.computePipeline(source, meterRoot.p, meter, "adaptEye");
        const auto uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        D3D12_RESOURCE_DESC b = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, 4 * sizeof(AquaFloat4),
                                 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0}, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, uav};
        r.create(history, b, D3D12_HEAP_TYPE_DEFAULT, sample);
        // Reuse the half-float mirror reducer. Only the red channel is sampled.
        r.image(glow, sunSize, sunSize, drawFormat(TargetGlow), 1, uav | D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, sample, sunLevels);
        r.dev->CreateRenderTargetView(glow.p, nullptr, r.slot(r.rtv.p, colorSlot(TargetGlow)));
        r.dev->CreateShaderResourceView(glow.p, nullptr, r.slot(r.srv.p, gpu::view::glow));
        grid.mipViews(r, glow.p, sunLevels, gpu::view::sunMips);
    }
    void accept() { readPair = 2 - readPair; }
    void resize(Renderer &r, LensTargets &images) {
        const auto flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        r.image(images.shafts, (r.w + 2) / 3, (r.h + 2) / 3, drawFormat(TargetShafts), 1, flags, sample);
        r.image(images.filmImage, r.w, r.h, drawFormat(TargetLens), 1, flags, sample);
        r.dev->CreateRenderTargetView(images.shafts.p, nullptr, r.slot(r.rtv.p, colorSlot(TargetShafts)));
        r.dev->CreateRenderTargetView(images.filmImage.p, nullptr, r.slot(r.rtv.p, colorSlot(TargetLens)));
        r.dev->CreateShaderResourceView(images.shafts.p, nullptr, r.slot(r.srv.p, gpu::view::air));
        r.dev->CreateShaderResourceView(images.filmImage.p, nullptr, r.slot(r.srv.p, gpu::view::lensImage));
    }
    void setOptics(Renderer &r, void *state, UINT detailMask) {
        bool depth = shore_effect_enabled(state, ShoreDepthOfField);
        // Supersampling needs the film target even if focus is switched off.
        r.flow.lens = depth || r.outputH != r.h;
        r.flow.adaptation = shore_effect_enabled(state, ShoreAdaptation);
        // Optics bit 3 selects the matching bank projection in streetView.
        if (r.tracingWater && r.bankVersion >= 2) detailMask |= 8u;
        if (r.bankVersion >= 3) detailMask |= 16u; // Shared dry kerb and wet edge.
        if (r.movingBank) detailMask |= 32u;
        if (r.meniscus) detailMask |= 64u;
        if (r.solarDisc && r.sunSize == shadowSize * 2) detailMask |= 128u;
        struct { float drift; UINT depth, adaptation, mask; } optics = {
            shore_focus_mix(state), depth, r.flow.adaptation, detailMask};
        r.cmd->SetGraphicsRoot32BitConstants(gpu::draw::Optics, 4, &optics, 0);
    }
    void meterEye(Renderer &r, void *state, MeterUpdate eye, MeterInputs inputs) {
        Resource *sources[] = {inputs.color, inputs.depth, inputs.mirror};
        struct { float distance, blend; UINT reset, pair; } lens = {
            shore_focus_distance(state), eye.blend, eye.fresh, readPair};
        for (auto texture : sources)
            r.transition(texture, sample, read);
        r.transition(history.p, sample, write);
        r.cmd->SetComputeRootSignature(meterRoot.p);
        r.cmd->SetComputeRootConstantBufferView(gpu::meter::Model, r.model->GetGPUVirtualAddress());
        r.bind(gpu::meter::exposure, gpu::base::exposure);
        r.cmd->SetComputeRootUnorderedAccessView(gpu::meter::historyBuffer, history->GetGPUVirtualAddress());
        r.cmd->SetComputeRoot32BitConstants(gpu::meter::Meter, 4, &lens, 0);
        r.cmd->SetPipelineState(meter.p);
        r.cmd->Dispatch(1, 1, 1);
        r.transition(history.p, write, sample);
        for (auto texture : sources)
            r.transition(texture, read, sample);
        r.cmd->SetGraphicsRootShaderResourceView(gpu::draw::eye, history->GetGPUVirtualAddress() +
                                                   (2 - readPair) * sizeof(AquaFloat4));
    }
    void expose(Renderer &r, Resource *texture, DrawPass pass, State after = sample) {
        r.transition(texture, sample, target, 0);
        r.beginTarget(pass);
        r.useDraw(pass);
        r.cmd->DrawInstanced(3, 1, 0, 0);
        r.endTarget();
        r.transition(texture, target, after, 0);
    }
    void photograph(Renderer &r, const LensTargets &images, void *state, MeterUpdate eye, Resource *dst, bool sunlight,
                    MeterInputs inputs, const Grid &grid) {
        r.viewport((r.w + 2) / 3, (r.h + 2) / 3);
        r.recordStep(StepAir);
        expose(r, images.shafts.p, PassShafts);
        r.recordStep(StepMeter);
        meterEye(r, state, eye, inputs);
        r.flow.sunlight = sunlight;
        if (sunlight) {
            r.recordStep(StepSun);
            r.viewport(sunSize, sunSize);
            expose(r, glow.p, PassHighlights, read);
            r.recordStep(StepBloom);
            grid.reduceMips(r, glow.p, sunLevels, gpu::view::sunMips, sunSize, sunSize);
        }
        r.viewport(r.w, r.h);
        if (r.flow.lens) {
            r.recordStep(StepWaterLens);
            expose(r, images.filmImage.p, PassWaterLens);
            r.recordStep(StepDevelop);
            r.viewport(r.outputW, r.outputH);
            r.display(dst, PassDevelop);
        } else {
            r.recordStep(StepWater);
            r.display(dst, PassWater);
        }
    }
};
} // namespace shore
