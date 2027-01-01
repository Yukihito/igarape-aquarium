#pragma once
#include "grid.h"
#include "packets.h"

namespace shore {
// One wind clock feeds all three vertex passes and both water receivers.
struct Ripples {
    static constexpr UINT waveSize = 1024, packetCount = AquaGustSlots * AquaPacketsPerGust;
    Ref<Resource> coast, packets, plants, slope, curve, contacts;
    Ref<PSO> prepare, breeze, waves;

    void pipelines(Renderer &r, const char *source, const Grid &grid) {
        r.computePipeline(source, grid.layout.p, prepare, "prepareWind");
        r.computePipeline(source, grid.layout.p, breeze, "plantWind");
        r.computePipeline(source, grid.layout.p, waves, "waveField");
    }
    void shoreline(Renderer &r, const BYTE *line, size_t x, size_t y, bool separate) {
        if (!line || !x || !y || x > 16384 || y > 16384)
            fail("shoreline", E_INVALIDARG);
        r.image(coast, UINT(x), UINT(y), DXGI_FORMAT_R8G8B8A8_UNORM, 1, D3D12_RESOURCE_FLAG_NONE,
              D3D12_RESOURCE_STATE_COPY_DEST);
        D3D12_TEXTURE_COPY_LOCATION src = {}, dst = {};
        auto shape = coast->GetDesc();
        UINT64 bytes;
        r.dev->GetCopyableFootprints(&shape, 0, 1, 0, &src.PlacedFootprint, nullptr, nullptr, &bytes);
        Ref<Resource> tmp;
        r.buffer(tmp, bytes, D3D12_HEAP_TYPE_UPLOAD);
        BYTE *base = r.map(tmp.p);
        for (size_t i = 0; i < y; i++)
            memcpy(base + i * src.PlacedFootprint.Footprint.RowPitch, line + 4 * x * i, 4 * x);
        tmp->Unmap(0, nullptr);
        src.pResource = tmp.p;
        src.Type = D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT;
        dst.pResource = coast.p;
        r.cmd->CopyTextureRegion(&dst, 0, 0, 0, &src, nullptr);
        r.transition(coast.p, D3D12_RESOURCE_STATE_COPY_DEST, both);
        r.submitAndWait();
        r.dev->CreateShaderResourceView(coast.p, nullptr, r.slot(r.srv.p, gpu::view::shoreMap));
        static_assert(sizeof(AquaWindPacket) == 32 && AquaPacketsPerGust == 10);
        static_assert(AquaSplashes <= 32 && AquaSplashes <= AquaWaveCount);
        r.buffer(contacts, (sizeof(ContactFrame) + 255) & ~255u,
               D3D12_HEAP_TYPE_UPLOAD);
        constexpr auto flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        D3D12_RESOURCE_DESC b = {D3D12_RESOURCE_DIMENSION_BUFFER, 0, sizeof(AquaWindPacket) * packetCount,
                                 1, 1, 1, DXGI_FORMAT_UNKNOWN, {1, 0}, D3D12_TEXTURE_LAYOUT_ROW_MAJOR, flags};
        r.create(packets, b, D3D12_HEAP_TYPE_DEFAULT, separate ? D3D12_RESOURCE_STATE_COMMON : both);
        D3D12_SHADER_RESOURCE_VIEW_DESC sd = {};
        sd.ViewDimension = D3D12_SRV_DIMENSION_BUFFER;
        sd.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
        sd.Buffer.NumElements = packetCount;
        sd.Buffer.StructureByteStride = sizeof(AquaWindPacket);
        r.dev->CreateShaderResourceView(packets.p, &sd, r.slot(r.srv.p, gpu::view::waveTable));
        D3D12_UNORDERED_ACCESS_VIEW_DESC ud = {};
        ud.ViewDimension = D3D12_UAV_DIMENSION_BUFFER;
        ud.Buffer.NumElements = packetCount;
        ud.Buffer.StructureByteStride = sizeof(AquaWindPacket);
        r.dev->CreateUnorderedAccessView(packets.p, nullptr, &ud, r.slot(r.srv.p, gpu::view::packetOut));
        auto field = [&](Ref<Resource> &obj, UINT width, UINT height, UINT input, UINT output, State ready) {
            r.image(obj, width, height, scene, 1, flags, ready);
            r.dev->CreateShaderResourceView(obj.p, nullptr, r.slot(r.srv.p, input));
            r.dev->CreateUnorderedAccessView(obj.p, nullptr, nullptr, r.slot(r.srv.p, output));
        };
        field(plants, 128, 192, gpu::view::branches, gpu::view::plants, read);
        field(slope, waveSize, waveSize, gpu::view::slopes, gpu::view::slopesOut, separate ? read : sample);
        field(curve, waveSize, waveSize, gpu::view::curvature, gpu::view::curvatureOut, separate ? read : sample);
    }
    void setContacts(Renderer &r, const AquaShoreDraw &draw) {
        BYTE *out = r.map(contacts.p);
        memcpy(out + offsetof(ContactFrame, steps), &draw.waves, sizeof(draw.waves));
        memcpy(out + offsetof(ContactFrame, wakes), draw.wakes, sizeof(draw.wakes));
        contacts->Unmap(0, nullptr);
        r.cmd->SetGraphicsRootConstantBufferView(gpu::draw::Contacts, contacts->GetGPUVirtualAddress());
        r.flow.waves = draw.model.frame.focus[3] > 0.f;
    }
    void bindGrid(Renderer &r, const Grid &grid) {
        r.cmd->SetComputeRootSignature(grid.layout.p);
        r.cmd->SetComputeRootConstantBufferView(gpu::wind::Model, r.model->GetGPUVirtualAddress());
    }
    void updatePackets(Renderer &r, bool separate) {
        r.transition(packets.p, separate ? D3D12_RESOURCE_STATE_COMMON : both, write);
        r.bind(gpu::wind::packet, gpu::base::packet);
        r.recordStep(StepPackets);
        r.cmd->SetPipelineState(prepare.p);
        r.cmd->Dispatch(1, 1, 1);
        r.transition(packets.p, write, separate ? read : both);
    }
    void updatePlants(Renderer &r) {
        r.transition(plants.p, read, write);
        r.bind(gpu::wind::grid, gpu::view::plants);
        r.recordStep(StepPlants);
        r.cmd->SetPipelineState(breeze.p);
        r.cmd->Dispatch(128 / 8, 192 / 8, 1);
        r.transition(plants.p, write, read);
    }
    void updateWaves(Renderer &r, State ready) {
        if (r.flow.waves) {
            r.recordStep(StepWaves);
            r.transition(slope.p, ready, write);
            r.transition(curve.p, ready, write);
            r.cmd->SetComputeRootConstantBufferView(gpu::wind::Contacts, contacts->GetGPUVirtualAddress());
            r.bind(gpu::wind::waves, gpu::base::waves);
            r.bind(gpu::wind::grid, gpu::view::slopesOut);
            r.bind(gpu::wind::curve, gpu::base::curve);
            r.cmd->SetPipelineState(waves.p);
            r.cmd->Dispatch(waveSize / 8, waveSize / 8, 1);
            r.transition(slope.p, write, ready);
            r.transition(curve.p, write, ready);
        }
    }
};
} // namespace shore
