#pragma once
// Camera pass writes display-like RGB and signed height, never opacity.
// Keep MSAA colour + reversed depth readable until both resolves complete.
// Heap: materials, resolved SRVs, reflection, wind, bed and lens, MSAA SRVs, resolve UAVs, then daylight compute views.
struct Water : Renderer {
    static constexpr DXGI_FORMAT scene = DXGI_FORMAT_R16G16B16A16_FLOAT;
    static constexpr UINT resolved = 23, bedSlots = 31, multisample = bedSlots + 7;
    static constexpr UINT outputs = multisample + 2, descriptors = outputs + 2;
    Ref<Resource> worldColor, worldZ;
    Ref<ID3D12RootSignature> resolveRoot;
    Ref<PSO> resolve, compose, dry, column, distance;
    bool layers = GetEnvironmentVariableW(L"IGARAPE_WATER_LAYERS", nullptr, 0) > 0;
    Water() : Renderer(2) {}
    void computePipeline(const char *source, ID3D12RootSignature *layout, Ref<PSO> &result, const char *entry) {
        Ref<ID3DBlob> cs;
        compile(source, entry, "cs_5_0", cs);
        D3D12_COMPUTE_PIPELINE_STATE_DESC d = {};
        d.pRootSignature = layout;
        d.CS = {cs->GetBufferPointer(), cs->GetBufferSize()};
        CHECK(dev->CreateComputePipelineState(&d, IID_PPV_ARGS(result.put())));
    }
    void waterPipelines(const char *source) {
        D3D12_DESCRIPTOR_RANGE ranges[] = {
            {D3D12_DESCRIPTOR_RANGE_TYPE_SRV, 2, 35, 0, 0},
            {D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 2, 0, 0, 2}};
        D3D12_ROOT_PARAMETER table = {};
        table.ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
        table.DescriptorTable = {2, ranges};
        D3D12_ROOT_SIGNATURE_DESC desc = {1, &table};
        Ref<ID3DBlob> bytes;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, bytes.put(), nullptr));
        CHECK(dev->CreateRootSignature(0, bytes->GetBufferPointer(), bytes->GetBufferSize(),
                                       IID_PPV_ARGS(resolveRoot.put())));
        computePipeline(source, resolveRoot.p, resolve, "resolveStreet");
    }
    void resize(UINT width, UINT height, HWND hwnd = nullptr) {
        if (width == w && height == h)
            return;
        Renderer::resize(width, height, hwnd, scene);
        D3D12_SHADER_RESOURCE_VIEW_DESC read = {};
        read.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2DMS;
        read.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
        read.Format = scene;
        dev->CreateShaderResourceView(color.p, &read, slot(srv.p, multisample));
        read.Format = DXGI_FORMAT_R32_FLOAT;
        dev->CreateShaderResourceView(z.p, &read, slot(srv.p, multisample + 1));
        auto target = [&](Ref<Resource> &obj, DXGI_FORMAT format, UINT index) {
            image(obj, w, h, format, 1, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
                  D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
            dev->CreateUnorderedAccessView(obj.p, nullptr, nullptr, slot(srv.p, outputs + index));
            dev->CreateShaderResourceView(obj.p, nullptr, slot(srv.p, resolved + index));
        };
        target(worldColor, scene, 0);
        target(worldZ, DXGI_FORMAT_R32_FLOAT, 1);
    }
    void resolveSamples() {
        cmd->OMSetRenderTargets(0, nullptr, FALSE, nullptr);
        const State read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        const State write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        const State sample = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
        transition(color.p, D3D12_RESOURCE_STATE_RENDER_TARGET, read);
        transition(z.p, D3D12_RESOURCE_STATE_DEPTH_WRITE, read);
        transition(worldColor.p, sample, write);
        transition(worldZ.p, sample, write);
        auto table = srv->GetGPUDescriptorHandleForHeapStart();
        table.ptr += multisample * dev->GetDescriptorHandleIncrementSize(srv->GetDesc().Type);
        cmd->SetComputeRootSignature(resolveRoot.p);
        cmd->SetComputeRootDescriptorTable(0, table);
        cmd->SetPipelineState(resolve.p);
        cmd->Dispatch((w + 7) / 8, (h + 7) / 8, 1);
        transition(worldColor.p, write, sample);
        transition(worldZ.p, write, sample);
        transition(color.p, read, D3D12_RESOURCE_STATE_RENDER_TARGET);
        transition(z.p, read, D3D12_RESOURCE_STATE_DEPTH_WRITE);
    }
    void display(Resource *dst, PSO *pass) {
        if (chain.p)
            transition(dst, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_RENDER_TARGET);
        auto view = slot(rtv.p, 1);
        dev->CreateRenderTargetView(dst, nullptr, view);
        cmd->OMSetRenderTargets(1, &view, FALSE, nullptr);
        cmd->SetPipelineState(pass);
        cmd->DrawInstanced(3, 1, 0, 0);
        if (chain.p)
            transition(dst, D3D12_RESOURCE_STATE_RENDER_TARGET, D3D12_RESOURCE_STATE_PRESENT);
    }
    // Extra views use the same submitted frame. No tick, no presentation,
    // no overwrite of the GPU timestamps used by --observe.
    void diagnostics(const char *png) {
        if (!layers)
            return;
        auto output = [&](PSO *pass, const char *suffix) {
            cmd->SetDescriptorHeaps(1, &srv.p);
            cmd->SetGraphicsRootSignature(root.p);
            cmd->SetGraphicsRootConstantBufferView(0, model->GetGPUVirtualAddress());
            cmd->SetGraphicsRootDescriptorTable(1, srv->GetGPUDescriptorHandleForHeapStart());
            cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            viewport(w, h);
            display(result.p, pass);
            copy();
            submit();
            char file[32768];
            int n = snprintf(file, sizeof(file), "%s.%s.png", png, suffix);
            if (n < 0 || size_t(n) >= sizeof(file))
                fail("water output path", E_INVALIDARG);
            save(file);
        };
        output(dry.p, "before");
        output(column.p, "water");
        output(distance.p, "distance");
    }
};
