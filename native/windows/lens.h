#pragma once
// World and reflection are resolved before metering. Keep the history
// across a resize and only advance it on the same boundary as the camera.
struct Lens : Bed {
    static constexpr UINT sunSize = 256, sunLevels = 6, sunPairs = Ripples::heapSize;
    static constexpr UINT heapSize = sunPairs + (sunLevels - 1) * 2;
    static constexpr UINT airSlot = bedSlots + 4, glowSlot = airSlot + 1, lensSlot = glowSlot + 1;
    Ref<Resource> shafts, glow, filmImage, history;
    Ref<ID3D12RootSignature> meterRoot;
    Ref<PSO> meter, scatter, highlights, negative, develop;
    UINT readPair = 0, detailMask = 0;
    bool fresh = true, blur = true;
    static constexpr State target = D3D12_RESOURCE_STATE_RENDER_TARGET;

    void meterPipeline(const char *source) {
        D3D12_DESCRIPTOR_RANGE range = {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 3, 23};
        D3D12_ROOT_PARAMETER params[4] = {};
        params[0].ParameterType = D3D12_ROOT_PARAMETER_TYPE_CBV;
        params[1].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
        params[1].DescriptorTable = {1, &range};
        params[2].ParameterType = D3D12_ROOT_PARAMETER_TYPE_UAV;
        params[3].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        params[3].Constants = {5, 0, 4};
        D3D12_STATIC_SAMPLER_DESC samplers[2] = {};
        for (UINT i = 0; i < 2; i++) {
            auto &s = samplers[i];
            s.Filter = i ? D3D12_FILTER_MIN_MAG_MIP_POINT : D3D12_FILTER_MIN_MAG_MIP_LINEAR;
            s.AddressU = s.AddressV = s.AddressW = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
            s.MaxLOD = D3D12_FLOAT32_MAX;
            s.ShaderRegister = 5 + i;
        }
        D3D12_ROOT_SIGNATURE_DESC desc = {4, params, 2, samplers};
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
        image(glow, sunSize, sunSize, scene, 1, uav | D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, sample, sunLevels);
        dev->CreateRenderTargetView(glow.p, nullptr, slot(rtv.p, 6));
        dev->CreateShaderResourceView(glow.p, nullptr, slot(srv.p, glowSlot));
        mipViews(glow.p, sunLevels, sunPairs);
    }
    void resizeLens() {
        const auto flags = D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET;
        image(shafts, (w + 2) / 3, (h + 2) / 3, DXGI_FORMAT_R16G16_FLOAT, 1, flags, sample);
        image(filmImage, w, h, scene, 1, flags, sample);
        dev->CreateRenderTargetView(shafts.p, nullptr, slot(rtv.p, 7));
        dev->CreateRenderTargetView(filmImage.p, nullptr, slot(rtv.p, 8));
        dev->CreateShaderResourceView(shafts.p, nullptr, slot(srv.p, airSlot));
        dev->CreateShaderResourceView(filmImage.p, nullptr, slot(srv.p, lensSlot));
    }
    void setOptics(void *state) {
        blur = shore_effect_enabled(state, ShoreDepthOfField);
        struct { float drift; UINT depth, adaptation, mask; } optics = {
            shore_focus_mix(state), blur, shore_effect_enabled(state, ShoreAdaptation), detailMask};
        cmd->SetGraphicsRoot32BitConstants(5, 4, &optics, 0);
    }
    void meterEye(void *state, float dt) {
        Resource *sources[] = {worldColor.p, worldZ.p, mirror.p};
        struct { float distance, blend; UINT reset, pair; } lens = {
            shore_focus_distance(state), dt > 0 ? 1.f - expf(-9.f * dt) : 1.f, fresh, readPair};
        for (auto texture : sources)
            transition(texture, sample, read);
        transition(history.p, sample, write);
        cmd->SetComputeRootSignature(meterRoot.p);
        cmd->SetComputeRootConstantBufferView(0, model->GetGPUVirtualAddress());
        bind(1, resolved);
        cmd->SetComputeRootUnorderedAccessView(2, history->GetGPUVirtualAddress());
        cmd->SetComputeRoot32BitConstants(3, 4, &lens, 0);
        cmd->SetPipelineState(meter.p);
        cmd->Dispatch(1, 1, 1);
        transition(history.p, write, sample);
        for (auto texture : sources)
            transition(texture, read, sample);
        cmd->SetGraphicsRootShaderResourceView(6, history->GetGPUVirtualAddress() +
                                                   (2 - readPair) * sizeof(AquaFloat4));
    }
    void acceptEye() {
        readPair = 2 - readPair;
        fresh = false;
    }
    void expose(Resource *texture, UINT index, PSO *pipeline, State after = sample) {
        transition(texture, sample, target, 0);
        auto view = slot(rtv.p, index);
        cmd->OMSetRenderTargets(1, &view, FALSE, nullptr);
        cmd->SetPipelineState(pipeline);
        cmd->DrawInstanced(3, 1, 0, 0);
        cmd->OMSetRenderTargets(0, nullptr, FALSE, nullptr);
        transition(texture, target, after, 0);
    }
    void photograph(void *state, float dt, Resource *dst, bool sunlight) {
        viewport((w + 2) / 3, (h + 2) / 3);
        expose(shafts.p, 7, scatter.p);
        meterEye(state, dt);
        if (sunlight) {
            viewport(sunSize, sunSize);
            expose(glow.p, 6, highlights.p, read);
            reduceMips(glow.p, sunLevels, sunPairs, sunSize, sunSize);
        }
        viewport(w, h);
        if (blur)
            expose(filmImage.p, 8, negative.p);
        display(dst, blur ? develop.p : compose.p);
    }
};
