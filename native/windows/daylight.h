#pragma once
// One frame in flight. Scratch descriptors for generating mips are reused
// only after submit() has retired the previous material. The dome rotates
// between three fixed UAVs without rewriting descriptors mid-dispatch.
struct Daylight : Water {
    static constexpr UINT volumeSize = 128, domeSize = 2048, albedos = 3, details = 8;
    static constexpr UINT scratch = Water::descriptors, noiseRead = scratch + 4 * 16;
    static constexpr UINT crackWrite = noiseRead + 1, noiseWrite = noiseRead + 2;
    static constexpr UINT skyWrite = noiseRead + 3, heapSize = skyWrite + 3;
    static constexpr auto write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
    static constexpr auto sample = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
    static constexpr auto read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
    static constexpr auto rgba8 = DXGI_FORMAT_R8G8B8A8_UNORM;
    Ref<Resource> maps[20], noise, dome[3];
    Ref<ID3D12RootSignature> bakeRoot;
    Ref<PSO> relief, shrink, cracks, volume, skyMap;
    int epoch = -1;
    UINT rowsReady = 0;
    void bakePipelines(const char *source) {
        using Range = D3D12_DESCRIPTOR_RANGE;
        constexpr auto S = D3D12_DESCRIPTOR_RANGE_TYPE_SRV, U = D3D12_DESCRIPTOR_RANGE_TYPE_UAV;
        Range bindings[] = {{S,2,32}, {U,2,2}, {S,1,34}, {U,1,4}, {U,1,5}, {U,1,6}};
        D3D12_ROOT_PARAMETER params[7] = {};
        for (UINT i = 0; i < 6; i++) {
            params[i].ParameterType = D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE;
            params[i].DescriptorTable = {1, bindings + i};
        }
        params[6].ParameterType = D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS;
        params[6].Constants = {1, 0, 6};
        D3D12_STATIC_SAMPLER_DESC samplers[2] = {};
        for (UINT i = 0; i < 2; i++) {
            auto &s = samplers[i];
            s.Filter = D3D12_FILTER_MIN_MAG_MIP_LINEAR;
            s.AddressU = s.AddressV = s.AddressW =
                i ? D3D12_TEXTURE_ADDRESS_MODE_WRAP : D3D12_TEXTURE_ADDRESS_MODE_CLAMP;
            s.MaxLOD = D3D12_FLOAT32_MAX;
            s.ShaderRegister = 3 + i;
        }
        D3D12_ROOT_SIGNATURE_DESC desc = {7, params, 2, samplers};
        Ref<ID3DBlob> bytes;
        CHECK(D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, bytes.put(), nullptr));
        CHECK(dev->CreateRootSignature(0, bytes->GetBufferPointer(), bytes->GetBufferSize(),
                                       IID_PPV_ARGS(bakeRoot.put())));
        auto make = [&](Ref<PSO> &p, const char *entry) {
            Ref<ID3DBlob> cs;
            compile(source, entry, "cs_5_0", cs);
            D3D12_COMPUTE_PIPELINE_STATE_DESC d = {};
            d.pRootSignature = bakeRoot.p;
            d.CS = {cs->GetBufferPointer(), cs->GetBufferSize()};
            CHECK(dev->CreateComputePipelineState(&d, IID_PPV_ARGS(p.put())));
        };
        make(relief, "bakeRelief");
        make(shrink, "downsample");
        make(cracks, "bakeCracks");
        make(volume, "makeCloudNoise");
        make(skyMap, "makeDome");
    }
    void bind(UINT parameter, UINT index) {
        auto gpu = srv->GetGPUDescriptorHandleForHeapStart();
        gpu.ptr += index * dev->GetDescriptorHandleIncrementSize(srv->GetDesc().Type);
        cmd->SetComputeRootDescriptorTable(parameter, gpu);
    }
    void bakeTile(const AquaPng &png, UINT i) {
        Ref<Resource> src;
        texture(png, src, scratch);
        auto d = src->GetDesc();
        if (d.MipLevels > 16)
            fail("relief mip count", E_INVALIDARG);
        transition(src.p, sample, read);
        UINT x = UINT(d.Width), y = d.Height;
        Ref<Resource> *pair[] = {&maps[albedos + i], &maps[details + i]};
        for (auto tex : pair)
            image(*tex, x, y, rgba8, 1, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, write, d.MipLevels);
        cmd->SetDescriptorHeaps(1, &srv.p);
        cmd->SetComputeRootSignature(bakeRoot.p);
        cmd->SetComputeRoot32BitConstant(6, i == 4, 5);
        // Both input slots of the first dispatch refer to the source tile.
        dev->CreateShaderResourceView(src.p, nullptr, slot(srv.p, scratch + 1));
        for (UINT level = 0; level < d.MipLevels; level++) {
            UINT offset = scratch + 4 * level;
            for (UINT k = 0; k < 2; k++) {
                Resource *tex = pair[k]->p;
                if (level) {
                    D3D12_SHADER_RESOURCE_VIEW_DESC prev = {};
                    prev.Format = rgba8;
                    prev.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
                    prev.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
                    prev.Texture2D.MostDetailedMip = level - 1;
                    prev.Texture2D.MipLevels = 1;
                    dev->CreateShaderResourceView(tex, &prev, slot(srv.p, offset + k));
                }
                D3D12_UNORDERED_ACCESS_VIEW_DESC dst = {};
                dst.Format = rgba8;
                dst.ViewDimension = D3D12_UAV_DIMENSION_TEXTURE2D;
                dst.Texture2D.MipSlice = level;
                dev->CreateUnorderedAccessView(tex, nullptr, &dst, slot(srv.p, offset + 2 + k));
            }
            bind(0, offset);
            bind(1, offset + 2);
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
            dev->CreateShaderResourceView(pair[k]->p, nullptr, slot(srv.p, (k ? details : albedos) + i));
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
        texture(im.sprigs, maps[2], 2);
        const AquaPng tiles[] = {im.silt, im.asphalt, im.concrete, im.humus, im.bark};
        for (UINT i = 0; i < 5; i++)
            bakeTile(tiles[i], i);
        texture(im.zinc, maps[13], 13);
        texture(im.plates, maps[14], 14);
        texture(im.danchi, maps[15], 15);
        texture(im.fallen, maps[16], 16);
        bool study = bank.len == 768 * 640 * 4;
        raw(bank, study ? 768 : 1024, study ? 640 : 2688, 1, 18);
        raw(im.relief, 512, 512, 3, 19);

        constexpr auto flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        image(maps[17], 2200, 5504, DXGI_FORMAT_R8_UNORM, 1, flags, write);
        dev->CreateUnorderedAccessView(maps[17].p, nullptr, nullptr, slot(srv.p, crackWrite));
        dev->CreateShaderResourceView(maps[17].p, nullptr, slot(srv.p, 17));
        D3D12_RESOURCE_DESC d = {D3D12_RESOURCE_DIMENSION_TEXTURE3D, 0, volumeSize, volumeSize,
                                 volumeSize, 1, DXGI_FORMAT_R8G8_UNORM, {1, 0}, D3D12_TEXTURE_LAYOUT_UNKNOWN, flags};
        create(noise, d, D3D12_HEAP_TYPE_DEFAULT, write);
        dev->CreateUnorderedAccessView(noise.p, nullptr, nullptr, slot(srv.p, noiseWrite));
        dev->CreateShaderResourceView(noise.p, nullptr, slot(srv.p, noiseRead));
        for (UINT i = 0; i < 3; i++) {
            image(dome[i], domeSize, domeSize, rgba8, 1, flags, sample);
            dev->CreateUnorderedAccessView(dome[i].p, nullptr, nullptr, slot(srv.p, skyWrite + i));
        }
        cmd->SetDescriptorHeaps(1, &srv.p);
        cmd->SetComputeRootSignature(bakeRoot.p);
        bind(3, crackWrite);
        cmd->SetPipelineState(cracks.p);
        cmd->Dispatch(2200 / 8, 5504 / 8, 1);
        transition(maps[17].p, write, sample);
        bind(4, noiseWrite);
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
                dev->CreateShaderResourceView(dome[(epoch + i) % 3].p, nullptr, slot(srv.p, 20 + i));
        }
        // Finish one maximum simulation step before the next swap.
        float progress = f.focus[0] * interval / (interval - .11f);
        UINT rows = (UINT(progress * domeSize) / 8 + 1) * 8;
        if (rows > domeSize)
            rows = domeSize;
        if (rows <= rowsReady)
            return;
        cmd->SetComputeRootSignature(bakeRoot.p);
        cmd->SetPipelineState(skyMap.p);
        bind(2, noiseRead);
        for (int i = reset ? 0 : 2; i <= 2; i++) {
            UINT start = i == 2 ? rowsReady : 0;
            UINT end = i == 2 ? rows : domeSize;
            UINT index = (epoch + i) % 3;
            float sun[] = {f.light[0], f.light[1], f.light[2], (epoch + i) * interval};
            cmd->SetComputeRoot32BitConstants(6, 4, sun, 0);
            cmd->SetComputeRoot32BitConstant(6, start, 4);
            bind(5, skyWrite + index);
            transition(dome[index].p, sample, write);
            cmd->Dispatch(domeSize / 8, (end - start) / 8, 1);
            transition(dome[index].p, write, sample);
        }
        rowsReady = rows;
    }
};
