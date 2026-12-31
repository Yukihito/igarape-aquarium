#pragma once
// World and reflection are resolved before metering. Keep the history
// across a resize and only advance it on the same boundary as the camera.
struct Lens : Bed {
    static constexpr UINT sunSize = 256, sunLevels = gpu::view::sunLevels;
    Ref<Resource> shafts, glow, filmImage, history;
    Ref<ID3D12RootSignature> meterRoot;
    Ref<PSO> meter;
    UINT readPair = 0, detailMask = 0;
    bool fresh = true;
    static constexpr State target = D3D12_RESOURCE_STATE_RENDER_TARGET;

    void meterPipeline(const char *source) {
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
        CHECK(dev->CreateRootSignature(0, bytes->GetBufferPointer(), bytes->GetBufferSize(),
                                       IID_PPV_ARGS(meterRoot.put())));
        computePipeline(source, meterRoot.p, meter, "adaptEye");
        const auto uav = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        D3D12_RESOURCE_DESC b = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, 4 * sizeof(AquaFloat4),
                                 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0}, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, uav};
        create(history, b, D3D12_HEAP_TYPE_DEFAULT, sample);
        // Reuse the half-float mirror reducer. Only the red channel is sampled.
        image(glow, sunSize, sunSize, drawFormat(TargetGlow), 1, uav | D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, sample, sunLevels);
        dev->CreateRenderTargetView(glow.p, nullptr, slot(rtv.p, colorSlot(TargetGlow)));
        dev->CreateShaderResourceView(glow.p, nullptr, slot(srv.p, gpu::view::glow));
        mipViews(glow.p, sunLevels, gpu::view::sunMips);
    }
    void resizeLens() {
        const auto flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        image(shafts, (w + 2) / 3, (h + 2) / 3, drawFormat(TargetShafts), 1, flags, sample);
        image(filmImage, w, h, drawFormat(TargetLens), 1, flags, sample);
        dev->CreateRenderTargetView(shafts.p, nullptr, slot(rtv.p, colorSlot(TargetShafts)));
        dev->CreateRenderTargetView(filmImage.p, nullptr, slot(rtv.p, colorSlot(TargetLens)));
        dev->CreateShaderResourceView(shafts.p, nullptr, slot(srv.p, gpu::view::air));
        dev->CreateShaderResourceView(filmImage.p, nullptr, slot(srv.p, gpu::view::lensImage));
    }
    void setOptics(void *state) {
        flow.lens = shore_effect_enabled(state, ShoreDepthOfField);
        flow.adaptation = shore_effect_enabled(state, ShoreAdaptation);
        struct { float drift; UINT depth, adaptation, mask; } optics = {
            shore_focus_mix(state), flow.lens, flow.adaptation, detailMask};
        cmd->SetGraphicsRoot32BitConstants(gpu::draw::Optics, 4, &optics, 0);
    }
    void meterEye(void *state, float dt) {
        Resource *sources[] = {worldColor.p, worldZ.p, mirror.p};
        struct { float distance, blend; UINT reset, pair; } lens = {
            shore_focus_distance(state), dt > 0 ? 1.f - expf(-9.f * dt) : 1.f, fresh, readPair};
        for (auto texture : sources)
            transition(texture, sample, read);
        transition(history.p, sample, write);
        cmd->SetComputeRootSignature(meterRoot.p);
        cmd->SetComputeRootConstantBufferView(gpu::meter::Model, model->GetGPUVirtualAddress());
        bind(gpu::meter::exposure, gpu::base::exposure);
        cmd->SetComputeRootUnorderedAccessView(gpu::meter::historyBuffer, history->GetGPUVirtualAddress());
        cmd->SetComputeRoot32BitConstants(gpu::meter::Meter, 4, &lens, 0);
        cmd->SetPipelineState(meter.p);
        cmd->Dispatch(1, 1, 1);
        transition(history.p, write, sample);
        for (auto texture : sources)
            transition(texture, read, sample);
        cmd->SetGraphicsRootShaderResourceView(gpu::draw::eye, history->GetGPUVirtualAddress() +
                                                   (2 - readPair) * sizeof(AquaFloat4));
    }
    void acceptEye() {
        readPair = 2 - readPair;
        fresh = false;
    }
    void expose(Resource *texture, DrawPass pass, State after = sample) {
        transition(texture, sample, target, 0);
        beginTarget(pass);
        useDraw(pass);
        cmd->DrawInstanced(3, 1, 0, 0);
        endTarget();
        transition(texture, target, after, 0);
    }
    void photograph(void *state, float dt, Resource *dst, bool sunlight) {
        viewport((w + 2) / 3, (h + 2) / 3);
        recordStep(StepAir);
        expose(shafts.p, PassShafts);
        recordStep(StepMeter);
        meterEye(state, dt);
        flow.sunlight = sunlight;
        if (sunlight) {
            recordStep(StepSun);
            viewport(sunSize, sunSize);
            expose(glow.p, PassHighlights, read);
            recordStep(StepBloom);
            reduceMips(glow.p, sunLevels, gpu::view::sunMips, sunSize, sunSize);
        }
        viewport(w, h);
        if (flow.lens) {
            recordStep(StepWaterLens);
            expose(filmImage.p, PassWaterLens);
            recordStep(StepDevelop);
            display(dst, PassDevelop);
        } else {
            recordStep(StepWater);
            display(dst, PassWater);
        }
    }
};
