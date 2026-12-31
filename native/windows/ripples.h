#pragma once
// One wind clock feeds all three vertex passes and both water receivers.
struct Ripples : Daylight {
    static constexpr UINT waveSize = 1024, packetCount = AquaGustSlots * AquaPacketsPerGust;
    static constexpr State both = State(read | sample);
    Ref<Resource> coast, packets, plants, slope, curve, contacts;
    Ref<Resource> mirror, reflected, reflectedZ;
    Ref<ID3D12RootSignature> windRoot;
    Ref<PSO> prepare, breeze, waves, reduce;
    UINT mw = 0, mh = 0, levels = 0;

    void windPipelines(const char *source) {
        D3D12_ROOT_PARAMETER params[gpu::wind::count] = {};
        gpu::wind::setup(params);
        D3D12_STATIC_SAMPLER_DESC sampler = {};
        sampler.Filter = D3D12_FILTER_MIN_MAG_MIP_LINEAR;
        sampler.AddressU = sampler.AddressV = sampler.AddressW = D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
        sampler.MaxLOD = D3D12_FLOAT32_MAX;
        sampler.ShaderRegister = gpu::reg::waterSampler;
        D3D12_ROOT_SIGNATURE_DESC desc = {gpu::wind::count, params, 1, &sampler};
        Ref<ID3DBlob> bytes;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, bytes.put(), nullptr));
        CHECK(dev->CreateRootSignature(0, bytes->GetBufferPointer(), bytes->GetBufferSize(),
                                       IID_PPV_ARGS(windRoot.put())));
        computePipeline(source, windRoot.p, prepare, "prepareWind");
        computePipeline(source, windRoot.p, breeze, "plantWind");
        computePipeline(source, windRoot.p, waves, "waveField");
        computePipeline(source, windRoot.p, reduce, "mirrorMip");
    }
    void shoreline(const BYTE *line, size_t x, size_t y) {
        if (!line || !x || !y || x > 16384 || y > 16384)
            fail("shoreline", E_INVALIDARG);
        image(coast, UINT(x), UINT(y), DXGI_FORMAT_R8G8_UNORM, 1, D3D12_RESOURCE_FLAG_NONE,
              D3D12_RESOURCE_STATE_COPY_DEST);
        D3D12_TEXTURE_COPY_LOCATION src = {}, dst = {};
        auto shape = coast->GetDesc();
        UINT64 bytes;
        dev->GetCopyableFootprints(&shape, 0, 1, 0, &src.PlacedFootprint, nullptr, nullptr, &bytes);
        Ref<Resource> tmp;
        buffer(tmp, bytes, D3D12_HEAP_TYPE_UPLOAD);
        BYTE *base = map(tmp.p);
        for (size_t i = 0; i < y; i++)
            memcpy(base + i * src.PlacedFootprint.Footprint.RowPitch, line + 2 * x * i, 2 * x);
        tmp->Unmap(0, nullptr);
        src.pResource = tmp.p;
        src.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        dst.pResource = coast.p;
        cmd->CopyTextureRegion(&dst, 0, 0, 0, &src, nullptr);
        transition(coast.p, D3D12_RESOURCE_STATE_COPY_DEST, both);
        submit();
        dev->CreateShaderResourceView(coast.p, nullptr, slot(srv.p, gpu::view::shoreMap));
        static_assert(sizeof(AquaWindPacket) == 32 && AquaPacketsPerGust == 10);
        static_assert(AquaSplashes <= 32 && AquaSplashes <= AquaWaveCount);
        buffer(contacts, (sizeof(ContactFrame) + 255) & ~255u,
               D3D12_HEAP_TYPE_UPLOAD);
        constexpr auto flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        D3D12_RESOURCE_DESC b = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, sizeof(AquaWindPacket) * packetCount,
                                 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0}, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, flags};
        create(packets, b, D3D12_HEAP_TYPE_DEFAULT, both);
        D3D12_SHADER_RESOURCE_VIEW_DESC sd = {};
        sd.ViewDimension = D3D12_SRV_DIMENSION_BUFFER;
        sd.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
        sd.Buffer.NumElements = packetCount;
        sd.Buffer.StructureByteStride = sizeof(AquaWindPacket);
        dev->CreateShaderResourceView(packets.p, &sd, slot(srv.p, gpu::view::waveTable));
        D3D12_UNORDERED_ACCESS_VIEW_DESC ud = {};
        ud.ViewDimension = D3D12_UAV_DIMENSION_BUFFER;
        ud.Buffer.NumElements = packetCount;
        ud.Buffer.StructureByteStride = sizeof(AquaWindPacket);
        dev->CreateUnorderedAccessView(packets.p, nullptr, &ud, slot(srv.p, gpu::view::packetOut));
        auto field = [&](Ref<Resource> &obj, UINT width, UINT height, UINT input, UINT output, State ready) {
            image(obj, width, height, scene, 1, flags, ready);
            dev->CreateShaderResourceView(obj.p, nullptr, slot(srv.p, input));
            dev->CreateUnorderedAccessView(obj.p, nullptr, nullptr, slot(srv.p, output));
        };
        field(plants, 128, 192, gpu::view::branches, gpu::view::plants, read);
        field(slope, waveSize, waveSize, gpu::view::slopes, gpu::view::slopesOut, sample);
        field(curve, waveSize, waveSize, gpu::view::curvature, gpu::view::curvatureOut, sample);
    }
    void updateWind(const AquaShoreDraw &draw) {
        BYTE *out = map(contacts.p);
        memcpy(out + offsetof(ContactFrame, steps), &draw.waves, sizeof(draw.waves));
        memcpy(out + offsetof(ContactFrame, wakes), draw.wakes, sizeof(draw.wakes));
        contacts->Unmap(0, nullptr);
        cmd->SetGraphicsRootConstantBufferView(gpu::draw::Contacts, contacts->GetGPUVirtualAddress());
        cmd->SetComputeRootSignature(windRoot.p);
        cmd->SetComputeRootConstantBufferView(gpu::wind::Model, model->GetGPUVirtualAddress());
        transition(packets.p, both, write);
        bind(gpu::wind::packet, gpu::base::packet);
        recordStep(StepPackets);
        cmd->SetPipelineState(prepare.p);
        cmd->Dispatch(1, 1, 1);
        transition(packets.p, write, both);
        transition(plants.p, read, write);
        bind(gpu::wind::grid, gpu::view::plants);
        recordStep(StepPlants);
        cmd->SetPipelineState(breeze.p);
        cmd->Dispatch(128 / 8, 192 / 8, 1);
        transition(plants.p, write, read);
        flow.waves = draw.model.frame.focus[3] > 0.f;
        if (flow.waves) {
            recordStep(StepWaves);
            transition(slope.p, sample, write);
            transition(curve.p, sample, write);
            bind(gpu::wind::waves, gpu::base::waves);
            bind(gpu::wind::grid, gpu::view::slopesOut);
            bind(gpu::wind::curve, gpu::base::curve);
            cmd->SetPipelineState(waves.p);
            cmd->Dispatch(waveSize / 8, waveSize / 8, 1);
            transition(slope.p, write, sample);
            transition(curve.p, write, sample);
        }
    }
    void resizeMirror() {
        mw = (w + 1) / 2;
        mh = (h + 1) / 2;
        levels = 1;
        while (levels < gpu::view::mirrorLevels && ((mw | mh) >> levels))
            ++levels;
        image(reflected, mw, mh, scene, mirrorSamples, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
              D3D12_RESOURCE_STATE_RENDER_TARGET);
        image(reflectedZ, mw, mh, depth, mirrorSamples, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
              D3D12_RESOURCE_STATE_DEPTH_WRITE);
        dev->CreateRenderTargetView(reflected.p, nullptr, slot(rtv.p, colorSlot(TargetMirror)));
        dev->CreateDepthStencilView(reflectedZ.p, nullptr, slot(dsv.p, gpu::dsv::mirror));
        image(mirror, mw, mh, scene, 1, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, sample, levels);
        dev->CreateShaderResourceView(mirror.p, nullptr, slot(srv.p, gpu::view::mirror));
        mipViews(mirror.p, levels, gpu::view::mirrorMips);
    }
    void mipViews(Resource *texture, UINT count, const gpu::view::Mip *mips) {
        for (UINT i = 1; i < count; i++) {
            auto mip = mips[i - 1];
            D3D12_SHADER_RESOURCE_VIEW_DESC sd = {};
            sd.Format = scene;
            sd.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
            sd.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
            sd.Texture2D.MostDetailedMip = i - 1;
            sd.Texture2D.MipLevels = 1;
            dev->CreateShaderResourceView(texture, &sd, slot(srv.p, mip.source));
            D3D12_UNORDERED_ACCESS_VIEW_DESC ud = {};
            ud.Format = scene;
            ud.ViewDimension = D3D12_UAV_DIMENSION_TEXTURE2D;
            ud.Texture2D.MipSlice = i;
            dev->CreateUnorderedAccessView(texture, nullptr, &ud, slot(srv.p, mip.output));
        }
    }
    void finishMirror() {
        constexpr auto target = D3D12_RESOURCE_STATE_RENDER_TARGET;
        constexpr auto src = D3D12_RESOURCE_STATE_RESOLVE_SOURCE, dst = D3D12_RESOURCE_STATE_RESOLVE_DEST;
        endTarget();
        transition(reflected.p, target, src);
        transition(mirror.p, sample, dst, 0);
        cmd->ResolveSubresource(mirror.p, 0, reflected.p, 0, scene);
        transition(reflected.p, src, target);
        transition(mirror.p, dst, read, 0);
        flow.mirrorMips = levels > 1;
        if (flow.mirrorMips)
            recordStep(StepMirrorMips);
        reduceMips(mirror.p, levels, gpu::view::mirrorMips, mw, mh);
    }
    // Base level enters in compute read state. Higher levels are still
    // pixel resources. Return the complete chain ready for the lens pass.
    void reduceMips(Resource *texture, UINT count, const gpu::view::Mip *mips, UINT width, UINT height) {
        cmd->SetComputeRootSignature(windRoot.p);
        cmd->SetPipelineState(reduce.p);
        for (UINT i = 1; i < count; i++) {
            auto mip = mips[i - 1];
            transition(texture, sample, write, i);
            bind(gpu::wind::mip, mip.source);
            bind(gpu::wind::grid, mip.output);
            auto groups = [i](UINT size) { return (size >> i) ? ((size >> i) + 7) / 8 : 1u; };
            cmd->Dispatch(groups(width), groups(height), 1);
            transition(texture, write, read, i);
        }
        transition(texture, read, sample);
    }
};
