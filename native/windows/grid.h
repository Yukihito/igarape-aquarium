#pragma once
#include "shore_formats.h"

namespace shore {
// Wind, reflection and bloom share the grid root layout. Both mip
// chains use one reduction PSO, without sharing their textures.
struct Grid {
    Ref<ID3D12RootSignature> layout;
    Ref<PSO> reduce;

    void pipelines(Renderer &r, const char *source) {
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
        CHECK(r.dev->CreateRootSignature(0, bytes->GetBufferPointer(), bytes->GetBufferSize(),
                                       IID_PPV_ARGS(layout.put())));
        r.computePipeline(source, layout.p, reduce, "mirrorMip");
    }
    void mipViews(Renderer &r, Resource *texture, UINT count, const gpu::view::Mip *mips) const {
        for (UINT i = 1; i < count; i++) {
            auto mip = mips[i - 1];
            D3D12_SHADER_RESOURCE_VIEW_DESC sd = {};
            sd.Format = scene;
            sd.ViewDimension = D3D12_SRV_DIMENSION_TEXTURE2D;
            sd.Shader4ComponentMapping = D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING;
            sd.Texture2D.MostDetailedMip = i - 1;
            sd.Texture2D.MipLevels = 1;
            r.dev->CreateShaderResourceView(texture, &sd, r.slot(r.srv.p, mip.source));
            D3D12_UNORDERED_ACCESS_VIEW_DESC ud = {};
            ud.Format = scene;
            ud.ViewDimension = D3D12_UAV_DIMENSION_TEXTURE2D;
            ud.Texture2D.MipSlice = i;
            r.dev->CreateUnorderedAccessView(texture, nullptr, &ud, r.slot(r.srv.p, mip.output));
        }
    }
    // Base level enters in compute read state. Higher levels are still
    // pixel resources. Return the complete chain ready for the lens pass.
    void reduceMips(Renderer &r, Resource *texture, UINT count, const gpu::view::Mip *mips, UINT width, UINT height) const {
        r.cmd->SetComputeRootSignature(layout.p);
        r.cmd->SetPipelineState(reduce.p);
        for (UINT i = 1; i < count; i++) {
            auto mip = mips[i - 1];
            r.transition(texture, sample, write, i);
            r.bind(gpu::wind::mip, mip.source);
            r.bind(gpu::wind::grid, mip.output);
            auto groups = [i](UINT size) { return (size >> i) ? ((size >> i) + 7) / 8 : 1u; };
            r.cmd->Dispatch(groups(width), groups(height), 1);
            r.transition(texture, write, read, i);
        }
        r.transition(texture, read, sample);
    }
};
} // namespace shore
