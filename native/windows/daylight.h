#pragma once
// One frame in flight. Scratch descriptors for generating mips are reused
// only after submit() has retired the previous material. The dome rotates
// between three fixed UAVs without rewriting descriptors mid-dispatch.
struct Daylight : Water {
    static constexpr UINT volumeSize = 128, domeSize = 2048;
    static constexpr auto write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
    static constexpr auto sample = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
    static constexpr auto read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
    static constexpr auto rgba8 = DXGI_FORMAT_R8G8B8A8_UNORM;
    Ref<Resource> maps[gpu::view::drawCount], noise, dome[gpu::view::skyCount];
    Ref<ID3D12RootSignature> bakeRoot;
    Ref<PSO> relief, shrink, cracks, volume, skyMap;
    int epoch = -1;
    UINT rowsReady = 0;
    void bakePipelines(const char *source) {
        D3D12_ROOT_PARAMETER params[gpu::bake::count] = {};
        gpu::bake::setup(params);
        D3D12_STATIC_SAMPLER_DESC samplers[2] = {};
        for (UINT i = 0; i < 2; i++) {
            auto &s = samplers[i];
            s.Filter = D3D12_FILTER_MIN_MAG_MIP_LINEAR;
            s.AddressU = s.AddressV = s.AddressW =
                i ? D3D12_TEXTURE_ADDRESS_MODE_WRAP : D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
            s.MaxLOD = D3D12_FLOAT32_MAX;
            s.ShaderRegister = i ? gpu::reg::volumeSampler : gpu::reg::edgeSampler;
        }
        D3D12_ROOT_SIGNATURE_DESC desc = {gpu::bake::count, params, 2, samplers};
        Ref<ID3DBlob> bytes;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, bytes.put(), nullptr));
        CHECK(dev->CreateRootSignature(0, bytes->GetBufferPointer(), bytes->GetBufferSize(),
                                       IID_PPV_ARGS(bakeRoot.put())));
        computePipeline(source, bakeRoot.p, relief, "bakeRelief");
        computePipeline(source, bakeRoot.p, shrink, "downsample");
        computePipeline(source, bakeRoot.p, cracks, "bakeCracks");
        computePipeline(source, bakeRoot.p, volume, "makeCloudNoise");
        computePipeline(source, bakeRoot.p, skyMap, "makeDome");
    }
    void bind(UINT parameter, UINT index) {
        auto desc = srv->GetDesc();
        if (index >= desc.NumDescriptors)
            fail("descriptor table index", E_INVALIDARG);
        auto gpu = srv->GetGPUDescriptorHandleForHeapStart();
        gpu.ptr += index * dev->GetDescriptorHandleIncrementSize(desc.Type);
        cmd->SetComputeRootDescriptorTable(parameter, gpu);
    }
    void bakeTile(const AquaPng &png, UINT color, UINT detail) {
        Ref<Resource> src;
        texture(png, src, gpu::view::src);
        auto d = src->GetDesc();
        if (d.MipLevels > gpu::view::tileLevels)
            fail("relief mip count", E_INVALIDARG);
        transition(src.p, sample, read);
        UINT x = UINT(d.Width), y = d.Height;
        Ref<Resource> *pair[] = {&maps[color], &maps[detail]};
        for (auto tex : pair)
            image(*tex, x, y, rgba8, 1, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, write, d.MipLevels);
        cmd->SetDescriptorHeaps(1, &srv.p);
        cmd->SetComputeRootSignature(bakeRoot.p);
        cmd->SetComputeRoot32BitConstant(gpu::bake::Bake, color == gpu::view::barkColor, 5);
        // Both input slots of the first dispatch refer to the source tile.
        dev->CreateShaderResourceView(src.p, nullptr, slot(srv.p, gpu::view::detailSrc));
        for (UINT level = 0; level < d.MipLevels; level++) {
            UINT offset = gpu::view::tileStride * level;
            const UINT inputs[] = {gpu::view::src, gpu::view::detailSrc};
            const UINT outputs[] = {gpu::view::albedoOut, gpu::view::detailOut};
            for (UINT k = 0; k < 2; k++) {
                Resource *tex = pair[k]->p;
                if (level) {
                    D3D12_SHADER_RESOURCE_VIEW_DESC prev = {};
                    prev.Format = rgba8;
                    prev.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
                    prev.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
                    prev.Texture2D.MostDetailedMip = level - 1;
                    prev.Texture2D.MipLevels = 1;
                    dev->CreateShaderResourceView(tex, &prev, slot(srv.p, offset + inputs[k]));
                }
                D3D12_UNORDERED_ACCESS_VIEW_DESC dst = {};
                dst.Format = rgba8;
                dst.ViewDimension = D3D12_UAV_DIMENSION_TEXTURE2D;
                dst.Texture2D.MipSlice = level;
                dev->CreateUnorderedAccessView(tex, nullptr, &dst, slot(srv.p, offset + outputs[k]));
            }
            bind(gpu::bake::tileInput, offset + gpu::view::src);
            bind(gpu::bake::tileOutput, offset + gpu::view::albedoOut);
            cmd->SetPipelineState(level ? shrink.p : relief.p);
            cmd->Dispatch((x + 7) / 8, (y + 7) / 8, 1);
            for (auto tex : pair)
                transition(tex->p, write, read, level);
            x = x > 1 ? x / 2 : 1;
            y = y > 1 ? y / 2 : 1;
        }
        for (auto tex : pair)
            transition(tex->p, read, sample);
        submit();
        for (UINT k = 0; k < 2; k++)
            dev->CreateShaderResourceView(pair[k]->p, nullptr, slot(srv.p, k ? detail : color));
    }
    void raw(AquaRawMap map, UINT x, UINT y, UINT layers, UINT index) {
        if (!map.len)
            x = y = 1;
        size_t size = size_t(x) * y * layers * 4;
        if (map.len && (!map.data || map.len != size))
            fail("terrain map", E_INVALIDARG);
        auto data = (BYTE *)calloc(size, 1);
        if (!data)
            fail("terrain map", E_OUTOFMEMORY);
        if (map.len)
            memcpy(data, map.data, size);
        rgba(data, x, y, layers, maps[index], index, layers > 1);
        free(data);
    }
    void landscape(const AquaShoreImages &im, AquaRawMap bank) {
        textures(im.cuticle);
        using namespace gpu::view;
        texture(im.sprigs, maps[leavesMap], leavesMap);
        bakeTile(im.silt, silt, siltDetail);
        bakeTile(im.asphalt, asphalt, asphaltDetail);
        bakeTile(im.concrete, poleColor, poleDetail);
        bakeTile(im.humus, humus, soilDetail);
        bakeTile(im.bark, barkColor, barkDetail);
        texture(im.zinc, maps[zinc], zinc);
        texture(im.plates, maps[env_plates], env_plates);
        texture(im.danchi, maps[flats], flats);
        texture(im.fallen, maps[fallen], fallen);
        bool study = bank.len == 768 * 640 * 4;
        raw(bank, study ? 768 : 1024, study ? 640 : 2688, 1, gpu::view::bank);
        raw(im.relief, 512, 512, 3, micro);

        constexpr auto flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        image(maps[gpu::view::cracks], 2200, 5504, DXGI_FORMAT_R8_UNORM, 1, flags, write);
        dev->CreateUnorderedAccessView(maps[gpu::view::cracks].p, nullptr, nullptr, slot(srv.p, gpu::view::boundsOut));
        dev->CreateShaderResourceView(maps[gpu::view::cracks].p, nullptr, slot(srv.p, gpu::view::cracks));
        D3D12_RESOURCE_DESC d = {D3D12_RESOURCE_DIMENSION_TEXTURE3D, 0, volumeSize, volumeSize,
                                 volumeSize, 1, DXGI_FORMAT_R8G8_UNORM, {1, 0}, D3D12_TEXTURE_LAYOUT_UNKNOWN, flags};
        create(noise, d, D3D12_HEAP_TYPE_DEFAULT, write);
        dev->CreateUnorderedAccessView(noise.p, nullptr, nullptr, slot(srv.p, gpu::view::noiseOut));
        dev->CreateShaderResourceView(noise.p, nullptr, slot(srv.p, gpu::view::field));
        for (UINT i = 0; i < gpu::view::skyCount; i++) {
            image(dome[i], domeSize, domeSize, rgba8, 1, flags, sample);
            dev->CreateUnorderedAccessView(dome[i].p, nullptr, nullptr, slot(srv.p, gpu::view::domeOut + i));
        }
        cmd->SetDescriptorHeaps(1, &srv.p);
        cmd->SetComputeRootSignature(bakeRoot.p);
        bind(gpu::bake::bounds, gpu::base::bounds);
        cmd->SetPipelineState(cracks.p);
        cmd->Dispatch(2200 / 8, 5504 / 8, 1);
        transition(maps[gpu::view::cracks].p, write, sample);
        bind(gpu::bake::noise, gpu::base::noise);
        cmd->SetPipelineState(volume.p);
        cmd->Dispatch(volumeSize / 8, volumeSize / 4, volumeSize / 4);
        transition(noise.p, write, read);
        submit();
    }
    void updateSky(AquaFrame &f) {
        constexpr float interval = 2.f;
        float clock = f.eyeTime[3] / interval;
        int now = int(clock);
        f.focus[0] = clock - now;
        f.focus[1] = interval;
        bool reset = false;
        if (epoch != now) {
            reset = epoch < 0 || now != epoch + 1 || rowsReady != domeSize;
            epoch = now;
            rowsReady = 0;
            for (UINT i = 0; i < 2; i++)
                dev->CreateShaderResourceView(dome[(epoch + i) % gpu::view::skyCount].p, nullptr, slot(srv.p, i ? gpu::view::nextSky : gpu::view::dawn));
        }
        // Finish one maximum simulation step before the next swap.
        float progress = f.focus[0] * interval / (interval - .11f);
        UINT rows = (UINT(progress * domeSize) / 8 + 1) * 8;
        if (rows > domeSize)
            rows = domeSize;
        if (!reset)
            flow.imported |= ImgSky;
        if (rows <= rowsReady)
            return;
        cmd->SetComputeRootSignature(bakeRoot.p);
        recordStep(reset ? StepSky : StepSkyRows);
        cmd->SetPipelineState(skyMap.p);
        bind(gpu::bake::cloud, gpu::base::cloud);
        for (int i = reset ? 0 : 2; i <= 2; i++) {
            UINT start = i == 2 ? rowsReady : 0;
            UINT end = i == 2 ? rows : domeSize;
            UINT index = (epoch + i) % gpu::view::skyCount;
            float sun[] = {f.light[0], f.light[1], f.light[2], (epoch + i) * interval};
            cmd->SetComputeRoot32BitConstants(gpu::bake::Bake, 4, sun, 0);
            cmd->SetComputeRoot32BitConstant(gpu::bake::Bake, start, 4);
            bind(gpu::bake::sky, gpu::view::domeOut + index);
            transition(dome[index].p, sample, write);
            cmd->Dispatch(domeSize / 8, (end - start) / 8, 1);
            transition(dome[index].p, write, sample);
        }
        rowsReady = rows;
    }
};
