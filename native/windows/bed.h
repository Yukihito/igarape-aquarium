#pragma once
// Static in world space. Camera moves, inspection changes and resizes
// do not invalidate the crawler patches or change the sun tile scale.
struct Bed : Ripples {
    static constexpr UINT filmSlot = 31, printSlot = 32, cloudSlot = 33, probeSlot = 34;
    static constexpr UINT filmWidth = 384 * AquaSwimWakes, filmHeight = 384;
    static constexpr UINT printWidth = AquaTrackColumns * AquaTrackTile;
    static constexpr UINT printHeight = (AquaCrawlers / AquaTrackColumns) * AquaTrackTile;
    static_assert(AquaCrawlers % AquaTrackColumns == 0);
    static constexpr auto filmFormat = DXGI_FORMAT_R16G16_FLOAT, printFormat = DXGI_FORMAT_R16_FLOAT;

    // b3 mirrors bed.hlsl. Only active plumes are read from the packet.
    struct BedFrame {
        AquaSwimmerShadow swimmers[AquaSwimWakes];
        AquaFloat4 patches[AquaCrawlers];
        AquaFloat4 printTime;
        AquaPlume plumes[AquaSiltCapacity];
    };
    static_assert(sizeof(BedFrame) == 16 * (AquaSwimWakes * (1 + AquaBellyStations)
                                           + AquaCrawlers + 1 + 4 * AquaSiltCapacity));
    Ref<Resource> membranes, tracks, irradiance, bedFrame, marks;
    Ref<PSO> film, prints, sediment;
    int printTick = -1;
    AquaFloat4 patches[AquaCrawlers] = {};

    void bedResources(AquaRawMap probes) {
        auto target = [&](Ref<Resource> &texture, DXGI_FORMAT format, UINT x, UINT y, UINT index, UINT rt) {
            image(texture, x, y, format, 1, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, sample);
            dev->CreateRenderTargetView(texture.p, nullptr, slot(rtv.p, rt));
            dev->CreateShaderResourceView(texture.p, nullptr, slot(srv.p, index));
        };
        target(membranes, filmFormat, filmWidth, filmHeight, filmSlot, 4);
        target(tracks, printFormat, printWidth, printHeight, printSlot, 5);
        buffer(bedFrame, (sizeof(BedFrame) + 255) & ~255u, D3D12_HEAP_TYPE_UPLOAD);
        // The same volume feeds the compute sky and the pixel shader for silt.
        transition(noise.p, read, both);
        dev->CreateShaderResourceView(noise.p, nullptr, slot(srv.p, cloudSlot));
        if (!probes.len) {
            D3D12_SHADER_RESOURCE_VIEW_DESC nullView = {};
            nullView.Format = rgba8;
            nullView.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE3D;
            nullView.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
            nullView.Texture3D.MipLevels = 1;
            dev->CreateShaderResourceView(nullptr, &nullView, slot(srv.p, probeSlot));
            submit();
            return;
        }
        constexpr UINT x = 71, y = 105, layers = 6 * 4;
        if (!probes.data || probes.len != x * y * layers * 4)
            fail("irradiance volume", E_INVALIDARG);
        D3D12_RESOURCE_DESC d = {D3D12_RESOURCE_DIMENSION_TEXTURE3D, 0, x, y, layers, 1, rgba8, {1, 0}};
        create(irradiance, d, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COPY_DEST);
        D3D12_TEXTURE_COPY_LOCATION src = {}, dst = {};
        UINT64 bytes;
        dev->GetCopyableFootprints(&d, 0, 1, 0, &src.PlacedFootprint, nullptr, nullptr, &bytes);
        Ref<Resource> tmp;
        buffer(tmp, bytes, D3D12_HEAP_TYPE_UPLOAD);
        BYTE *base = map(tmp.p);
        for (UINT row = 0; row < y * layers; row++)
            memcpy(base + row * src.PlacedFootprint.Footprint.RowPitch, probes.data + row * x * 4, x * 4);
        tmp->Unmap(0, nullptr);
        src.pResource = tmp.p;
        src.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        dst.pResource = irradiance.p;
        cmd->CopyTextureRegion(&dst, 0, 0, 0, &src, nullptr);
        transition(irradiance.p, D3D12_RESOURCE_STATE_COPY_DEST, sample);
        submit();
        dev->CreateShaderResourceView(irradiance.p, nullptr, slot(srv.p, probeSlot));
    }
    UINT copyTracks(void *state) {
        AquaTracks data;
        if (!shore_tracks(state, &data, sizeof(data)) || data.imprintCount > UINT_MAX / sizeof(AquaImprint)
            || (data.imprintCount && !data.imprints))
            fail("shore_tracks", E_INVALIDARG);
        memcpy(patches, data.patches, sizeof(patches));
        if (!data.imprintCount)
            return 0;
        // Copy the borrowed Rust slice before any visibility query. Only one
        // frame is in flight, so reuse the upload buffer at its high water mark.
        UINT bytes = UINT(data.imprintCount * sizeof(AquaImprint));
        if (!marks.p || marks->GetDesc().Width < bytes)
            buffer(marks, (UINT64(bytes) + 65535) & ~UINT64(65535), D3D12_HEAP_TYPE_UPLOAD);
        memcpy(map(marks.p), data.imprints, bytes);
        marks->Unmap(0, nullptr);
        return UINT(data.imprintCount);
    }
    void clearedTarget(Resource *texture, UINT index, UINT width, UINT height) {
        transition(texture, sample, D3D12_RESOURCE_STATE_RENDER_TARGET);
        viewport(width, height);
        const float zero[4] = {};
        auto rt = slot(rtv.p, index);
        cmd->OMSetRenderTargets(1, &rt, FALSE, nullptr);
        cmd->ClearRenderTargetView(rt, zero, 0, nullptr);
    }
    void illuminateBed(void *state, const AquaShoreDraw &packet, const AquaShoreRanges &ranges) {
        int tick = int(floorf(packet.model.frame.eyeTime[3] * AquaContactHz));
        UINT count = tick == printTick ? 0 : copyTracks(state);
        BedFrame data = {};
        memcpy(data.swimmers, packet.shadows, sizeof(data.swimmers));
        memcpy(data.patches, patches, sizeof(data.patches));
        data.printTime[0] = float(tick) / AquaContactHz;
        memcpy(data.plumes, packet.plumes, sizeof(AquaPlume) * packet.plumeCount);
        memcpy(map(bedFrame.p), &data, sizeof(data));
        bedFrame->Unmap(0, nullptr);
        cmd->SetGraphicsRootConstantBufferView(3, bedFrame->GetGPUVirtualAddress());
        if (tick != printTick) {
            clearedTarget(tracks.p, 5, printWidth, printHeight);
            if (count) {
                cmd->SetGraphicsRootShaderResourceView(4, marks->GetGPUVirtualAddress());
                cmd->SetPipelineState(prints.p);
                cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
                cmd->DrawInstanced(4, count, 0, 0);
                cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            }
            transition(tracks.p, D3D12_RESOURCE_STATE_RENDER_TARGET, sample);
        }
        clearedTarget(membranes.p, 4, filmWidth, filmHeight);
        cmd->SetPipelineState(film.p);
        cmd->DrawIndexedInstanced(UINT(ranges.end - ranges.translucentStart), 1,
                                  UINT(ranges.translucentStart), 0, 0);
        transition(membranes.p, D3D12_RESOURCE_STATE_RENDER_TARGET, sample);
        pendingTick = tick;
    }
    int pendingTick = -1;
    void drawSediment(UINT count) {
        if (!count)
            return;
        cmd->SetPipelineState(sediment.p);
        cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        cmd->DrawInstanced(4, count * 4 * AquaMotesPerSite, 0, 0);
        cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    }
};
