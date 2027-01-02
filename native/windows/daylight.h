#pragma once
#include "shore_formats.h"
#include "../shore_history.h"

namespace shore {
// During startup, scratch descriptors for generating mips are reused
// only after submitAndWait() has retired the previous material. The dome rotates
// between three fixed UAVs without rewriting descriptors mid-dispatch.
struct Daylight {
    static constexpr UINT volumeSize = 128;
    Ref<Resource> maps[gpu::view::drawCount], noise, dome[gpu::view::skyCount];
    Ref<ID3D12RootSignature> bakeRoot;
    Ref<PSO> relief, shrink, cracks, volume, skyMap;
    // A CPU descriptor write survives a discarded command list.
    int boundEpoch = -1;
    void pipelines(Renderer &r, const char *source) {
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
        CHECK(r.dev->CreateRootSignature(0, bytes->GetBufferPointer(), bytes->GetBufferSize(),
                                       IID_PPV_ARGS(bakeRoot.put())));
        r.computePipeline(source, bakeRoot.p, relief, "bakeRelief");
        r.computePipeline(source, bakeRoot.p, shrink, "downsample");
        r.computePipeline(source, bakeRoot.p, cracks, "bakeCracks");
        r.computePipeline(source, bakeRoot.p, volume, "makeCloudNoise");
        r.computePipeline(source, bakeRoot.p, skyMap, "makeDome");
    }
    void bakeTile(Renderer &r, const AquaPng &png, UINT albedo, UINT detail) {
        Ref<Resource> src;
        r.texture(png, src, gpu::view::src);
        auto d = src->GetDesc();
        if (d.MipLevels > gpu::view::tileLevels)
            fail("relief mip count", E_INVALIDARG);
        r.transition(src.p, sample, read);
        UINT x = UINT(d.Width), y = d.Height;
        Ref<Resource> *pair[] = {&maps[albedo], &maps[detail]};
        for (auto tex : pair)
            r.image(*tex, x, y, rgba8, 1, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, write, d.MipLevels);
        r.cmd->SetDescriptorHeaps(1, &r.srv.p);
        r.cmd->SetComputeRootSignature(bakeRoot.p);
        r.cmd->SetComputeRoot32BitConstant(gpu::bake::Bake, albedo == gpu::view::barkColor, 5);
        // Both input slots of the first dispatch refer to the source tile.
        r.dev->CreateShaderResourceView(src.p, nullptr, r.slot(r.srv.p, gpu::view::detailSrc));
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
                    r.dev->CreateShaderResourceView(tex, &prev, r.slot(r.srv.p, offset + inputs[k]));
                }
                D3D12_UNORDERED_ACCESS_VIEW_DESC dst = {};
                dst.Format = rgba8;
                dst.ViewDimension = D3D12_UAV_DIMENSION_TEXTURE2D;
                dst.Texture2D.MipSlice = level;
                r.dev->CreateUnorderedAccessView(tex, nullptr, &dst, r.slot(r.srv.p, offset + outputs[k]));
            }
            r.bind(gpu::bake::tileInput, offset + gpu::view::src);
            r.bind(gpu::bake::tileOutput, offset + gpu::view::albedoOut);
            r.cmd->SetPipelineState(level ? shrink.p : relief.p);
            r.cmd->Dispatch((x + 7) / 8, (y + 7) / 8, 1);
            for (auto tex : pair)
                r.transition(tex->p, write, read, level);
            x = x > 1 ? x / 2 : 1;
            y = y > 1 ? y / 2 : 1;
        }
        for (auto tex : pair)
            r.transition(tex->p, read, sample);
        r.submitAndWait();
        for (UINT k = 0; k < 2; k++)
            r.dev->CreateShaderResourceView(pair[k]->p, nullptr, r.slot(r.srv.p, k ? detail : albedo));
    }
    template<UINT channels = 4>
    void raw(Renderer &r, AquaRawMap map, UINT x, UINT y, UINT layers, UINT index) {
        if (!map.len)
            x = y = 1;
        size_t size = size_t(x) * y * layers * channels;
        if (map.len && (!map.data || map.len != size))
            fail("terrain map", E_INVALIDARG);
        auto data = (BYTE *)calloc(size, 1);
        if (!data)
            fail("terrain map", E_OUTOFMEMORY);
        if (map.len)
            memcpy(data, map.data, size);
        r.uploadPixels<channels>(data, x, y, layers, maps[index], index, layers > 1 || channels == 1);
        free(data);
    }
    void leafAtlas(Renderer &r, const AquaShoreImages &im) {
        UINT w, h, x, y;
        BYTE *sprigs, *canopy;
        r.images.load(im.sprigs, w, h, sprigs);
        r.images.load(im.canopy, x, y, canopy);
        if (w != x || h != y || h > 8192)
            fail("foliage atlas dimensions", E_INVALIDARG);
        const size_t bytes = size_t(w) * h * 4;
        auto atlas = (BYTE *)realloc(sprigs, 2 * bytes);
        if (!atlas)
            fail("foliage atlas", E_OUTOFMEMORY);
        memcpy(atlas + bytes, canopy, bytes);
        free(canopy);
        r.uploadPixels<4>(atlas, w, 2 * h, 1, maps[gpu::view::leavesMap], gpu::view::leavesMap);
        free(atlas);
    }
    void landscape(Renderer &r, const AquaShoreImages &im, AquaRawMap bank) {
        r.textures(im.cuticle);
        using namespace gpu::view;
        leafAtlas(r, im);
        bakeTile(r, im.silt, silt, siltDetail);
        bakeTile(r, im.asphalt, asphalt, asphaltDetail);
        bakeTile(r, im.concrete, poleColor, poleDetail);
        bakeTile(r, im.humus, humus, soilDetail);
        bakeTile(r, im.bark, barkColor, barkDetail);
        r.texture(im.zinc, maps[zinc], zinc);
        r.texture(im.plates, maps[env_plates], env_plates);
        r.texture(im.danchi, maps[flats], flats);
        r.texture(im.fallen, maps[fallen], fallen);
        bool study = bank.len == 768 * 640 * 4;
        raw(r, bank, study ? 768 : 1024, study ? 640 : 2688, 1, gpu::view::bank);
        raw<1>(r, im.powerShadow, 1792, 3584, 1, powerShadow);
        raw(r, im.relief, 512, 512, 3, micro);

        constexpr auto flags = D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS;
        r.image(maps[gpu::view::cracks], 2200, 5504, DXGI_FORMAT_R8_UNORM, 1, flags, write);
        r.dev->CreateUnorderedAccessView(maps[gpu::view::cracks].p, nullptr, nullptr, r.slot(r.srv.p, gpu::view::boundsOut));
        r.dev->CreateShaderResourceView(maps[gpu::view::cracks].p, nullptr, r.slot(r.srv.p, gpu::view::cracks));
        D3D12_RESOURCE_DESC d = {D3D12_RESOURCE_DIMENSION_TEXTURE3D, 0, volumeSize, volumeSize,
                                 volumeSize, 1, DXGI_FORMAT_R8G8_UNORM, {1, 0}, D3D12_TEXTURE_LAYOUT_UNKNOWN, flags};
        r.create(noise, d, D3D12_HEAP_TYPE_DEFAULT, write);
        r.dev->CreateUnorderedAccessView(noise.p, nullptr, nullptr, r.slot(r.srv.p, gpu::view::noiseOut));
        r.dev->CreateShaderResourceView(noise.p, nullptr, r.slot(r.srv.p, gpu::view::field));
        for (UINT i = 0; i < gpu::view::skyCount; i++) {
            r.image(dome[i], DomeSize, DomeSize, rgba8, 1, flags, sample);
            r.dev->CreateUnorderedAccessView(dome[i].p, nullptr, nullptr, r.slot(r.srv.p, gpu::view::domeOut + i));
        }
        r.cmd->SetDescriptorHeaps(1, &r.srv.p);
        r.cmd->SetComputeRootSignature(bakeRoot.p);
        r.bind(gpu::bake::bounds, gpu::base::bounds);
        r.cmd->SetPipelineState(cracks.p);
        r.cmd->Dispatch(2200 / 8, 5504 / 8, 1);
        r.transition(maps[gpu::view::cracks].p, write, sample);
        r.bind(gpu::bake::noise, gpu::base::noise);
        r.cmd->SetPipelineState(volume.p);
        r.cmd->Dispatch(volumeSize / 8, volumeSize / 4, volumeSize / 4);
        // The sky samples this volume in compute, sediment in the pixel shader.
        r.transition(noise.p, write, both);
        r.dev->CreateShaderResourceView(noise.p, nullptr, r.slot(r.srv.p, gpu::view::cloudField));
        r.submitAndWait();
    }
    void updateSky(Renderer &r, AquaFrame &f, ShoreHistory &next) {
        auto sky = planSky(&next, &f);
        int epoch = next.skyEpoch;
        if (boundEpoch != epoch) {
            // Only the SRV pair rotates. Retire users before rewriting it.
            r.beforeDescriptorChange();
            boundEpoch = epoch;
            for (UINT i = 0; i < 2; i++)
                r.dev->CreateShaderResourceView(dome[(epoch + i) % gpu::view::skyCount].p, nullptr, r.slot(r.srv.p, i ? gpu::view::nextSky : gpu::view::dawn));
        }
        if (!sky.reset)
            r.flow.imported |= ImgSky;
        if (sky.start == sky.end)
            return;
        r.cmd->SetComputeRootSignature(bakeRoot.p);
        r.recordStep(sky.reset ? StepSky : StepSkyRows);
        r.cmd->SetPipelineState(skyMap.p);
        r.bind(gpu::bake::cloud, gpu::base::cloud);
        for (int i = sky.reset ? 0 : 2; i <= 2; i++) {
            UINT start = i == 2 ? sky.start : 0;
            UINT end = i == 2 ? sky.end : DomeSize;
            UINT index = (epoch + i) % gpu::view::skyCount;
            float sun[] = {f.light[0], f.light[1], f.light[2], (epoch + i) * SkyInterval};
            r.cmd->SetComputeRoot32BitConstants(gpu::bake::Bake, 4, sun, 0);
            r.cmd->SetComputeRoot32BitConstant(gpu::bake::Bake, start, 4);
            r.bind(gpu::bake::sky, gpu::view::domeOut + index);
            r.transition(dome[index].p, sample, write);
            r.cmd->Dispatch(DomeSize / 8, (end - start) / 8, 1);
            r.transition(dome[index].p, write, sample);
        }
    }
};
} // namespace shore
