#pragma once
#include "shore_formats.h"
#include "packets.h"
#include "../suspension.h"
#include "../shore_history.h"

namespace shore {
// Static in world space. Camera moves, inspection changes and resizes
// do not invalidate the crawler patches or change the sun tile scale.
struct Bed {
    UINT filmHeight = 384;
    UINT filmWidth() const { return filmHeight * AquaSwimWakes; }
    static constexpr UINT printWidth = AquaTrackColumns * AquaTrackTile;
    static constexpr UINT printHeight = (AquaCrawlers / AquaTrackColumns) * AquaTrackTile;
    static_assert(AquaCrawlers % AquaTrackColumns == 0);

    Ref<Resource> membranes, tracks, irradiance, bedFrame, marks;

    void upload(Renderer &r, AquaRawMap probes) {
        auto target = [&](Ref<Resource> &texture, DrawTarget id, UINT x, UINT y, UINT index) {
            r.image(texture, x, y, drawFormat(id), 1, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET, sample);
            r.dev->CreateRenderTargetView(texture.p, nullptr, r.slot(r.rtv.p, colorSlot(id)));
            r.dev->CreateShaderResourceView(texture.p, nullptr, r.slot(r.srv.p, index));
        };
        target(membranes, TargetMembranes, filmWidth(), filmHeight, gpu::view::membraneMap);
        target(tracks, TargetTracks, printWidth, printHeight, gpu::view::printMap);
        r.buffer(bedFrame, (sizeof(BedFrame) + 255) & ~255u, D3D12_HEAP_TYPE_UPLOAD);
        if (!probes.len) {
            D3D12_SHADER_RESOURCE_VIEW_DESC nullView = {};
            nullView.Format = rgba8;
            nullView.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE3D;
            nullView.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
            nullView.Texture3D.MipLevels = 1;
            r.dev->CreateShaderResourceView(nullptr, &nullView, r.slot(r.srv.p, gpu::view::probes));
            r.submitAndWait();
            return;
        }
        constexpr UINT x = 71, y = 105, layers = 6 * 4;
        if (!probes.data || probes.len != x * y * layers * 4)
            fail("irradiance volume", E_INVALIDARG);
        D3D12_RESOURCE_DESC d = {D3D12_RESOURCE_DIMENSION_TEXTURE3D, 0, x, y, layers, 1, rgba8, {1, 0}};
        r.create(irradiance, d, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COPY_DEST);
        D3D12_TEXTURE_COPY_LOCATION src = {}, dst = {};
        UINT64 bytes;
        r.dev->GetCopyableFootprints(&d, 0, 1, 0, &src.PlacedFootprint, nullptr, nullptr, &bytes);
        Ref<Resource> tmp;
        r.buffer(tmp, bytes, D3D12_HEAP_TYPE_UPLOAD);
        BYTE *base = r.map(tmp.p);
        for (UINT row = 0; row < y * layers; row++)
            memcpy(base + row * src.PlacedFootprint.Footprint.RowPitch, probes.data + row * x * 4, x * 4);
        tmp->Unmap(0, nullptr);
        src.pResource = tmp.p;
        src.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        dst.pResource = irradiance.p;
        r.cmd->CopyTextureRegion(&dst, 0, 0, 0, &src, nullptr);
        r.transition(irradiance.p, D3D12_RESOURCE_STATE_COPY_DEST, sample);
        r.submitAndWait();
        r.dev->CreateShaderResourceView(irradiance.p, nullptr, r.slot(r.srv.p, gpu::view::probes));
    }
    UINT copyTracks(Renderer &r, void *state, ShoreHistory &next) {
        AquaTracks data;
        if (!shore_tracks(state, &data, sizeof(data)) || data.imprintCount > UINT_MAX / sizeof(AquaImprint)
            || (data.imprintCount && !data.imprints))
            fail("shore_tracks", E_INVALIDARG);
        memcpy(next.patches, data.patches, sizeof(next.patches));
        if (!data.imprintCount)
            return 0;
        // Copy the borrowed Rust slice before any visibility query. Reuse
        // this recording slot's upload buffer at its high water mark.
        UINT bytes = UINT(data.imprintCount * sizeof(AquaImprint));
        if (!marks.p || marks->GetDesc().Width < bytes)
            r.buffer(marks, (UINT64(bytes) + 65535) & ~UINT64(65535), D3D12_HEAP_TYPE_UPLOAD);
        memcpy(r.map(marks.p), data.imprints, bytes);
        marks->Unmap(0, nullptr);
        return UINT(data.imprintCount);
    }
    void clearedTarget(Renderer &r, Resource *texture, DrawPass pass, UINT width, UINT height) {
        r.transition(texture, sample, D3D12_RESOURCE_STATE_RENDER_TARGET);
        r.viewport(width, height);
        r.beginTarget(pass, true);
    }
    void illuminate(Renderer &r, void *state, const AquaShoreDraw &packet, const AquaShoreRanges &ranges,
                       ShoreHistory &next) {
        bool refresh = updateTracks(&next, packet.model.frame.eyeTime[3]);
        UINT count = refresh ? copyTracks(r, state, next) : 0;
        BedFrame data = {};
        memcpy(data.swimmers, packet.shadows, sizeof(data.swimmers));
        memcpy(data.patches, next.patches, sizeof(data.patches));
        data.printTime[0] = float(next.printTick) / AquaContactHz;
        memcpy(data.plumes, packet.plumes, sizeof(AquaPlume) * packet.plumeCount);
        packSuspension(&packet, &data.mud, data.mudShape);
        memcpy(r.map(bedFrame.p), &data, sizeof(data));
        bedFrame->Unmap(0, nullptr);
        r.cmd->SetGraphicsRootConstantBufferView(gpu::draw::Bed, bedFrame->GetGPUVirtualAddress());
        if (refresh) {
            r.recordStep(StepTracks);
            clearedTarget(r, tracks.p, PassFootprints, printWidth, printHeight);
            if (count) {
                r.cmd->SetGraphicsRootShaderResourceView(gpu::draw::marks, marks->GetGPUVirtualAddress());
                r.useDraw(PassFootprints);
                r.cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
                r.cmd->DrawInstanced(4, count, 0, 0);
                r.cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            }
            r.transition(tracks.p, D3D12_RESOURCE_STATE_RENDER_TARGET, sample);
        } else {
            r.flow.imported |= ImgTracks;
        }
        r.recordStep(StepMembranes);
        if (r.profileMembranes)
            r.cmd->EndQuery(r.timers.p, D3D12_QUERY_TYPE_TIMESTAMP, r.timeCount);
        clearedTarget(r, membranes.p, PassMembranes, filmWidth(), filmHeight);
        r.useDraw(PassMembranes);
        r.cmd->DrawIndexedInstanced(UINT(ranges.end - ranges.translucentStart), 1,
                                  UINT(ranges.translucentStart), 0, 0);
        r.transition(membranes.p, D3D12_RESOURCE_STATE_RENDER_TARGET, sample);
    }
    void drawSediment(Renderer &r, UINT count) {
        if (!count)
            return;
        r.useDraw(PassSediment);
        r.cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLESTRIP);
        r.cmd->DrawInstanced(4, count * 4 * AquaMotesPerSite, 0, 0);
        r.cmd->IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    }
};
} // namespace shore
