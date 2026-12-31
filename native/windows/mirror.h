#pragma once
#include "grid.h"

namespace shore {
// Only the resolved mirror is sampled by the lens.
struct Mirror {
    Ref<Resource> mirror, reflected, reflectedZ;
    UINT mw = 0, mh = 0, levels = 0;

    void resize(Renderer &r, const Grid &grid, UINT trialHeight) {
        mw = trialHeight ? trialHeight * 16 / 9 : (r.w + 1) / 2;
        mh = trialHeight ? trialHeight : (r.h + 1) / 2;
        levels = 1;
        while (levels < gpu::view::mirrorLevels && ((mw | mh) >> levels))
            ++levels;
        r.image(reflected, mw, mh, scene, r.mirrorSamples, D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,
              D3D12_RESOURCE_STATE_RENDER_TARGET);
        r.image(reflectedZ, mw, mh, depth, r.mirrorSamples, D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,
              D3D12_RESOURCE_STATE_DEPTH_WRITE);
        r.dev->CreateRenderTargetView(reflected.p, nullptr, r.slot(r.rtv.p, colorSlot(TargetMirror)));
        r.dev->CreateDepthStencilView(reflectedZ.p, nullptr, r.slot(r.dsv.p, gpu::dsv::mirror));
        r.image(mirror, mw, mh, scene, 1, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, sample, levels);
        r.dev->CreateShaderResourceView(mirror.p, nullptr, r.slot(r.srv.p, gpu::view::mirror));
        grid.mipViews(r, mirror.p, levels, gpu::view::mirrorMips);
        if (trialHeight) {
            UINT64 bytes = 0;
            Resource *images[] = {reflected.p, reflectedZ.p, mirror.p};
            for (auto *resource : images) {
                auto desc = resource->GetDesc();
                bytes += r.dev->GetResourceAllocationInfo(0, 1, &desc).SizeInBytes;
            }
            printf("mirror,%u,%u,%u,%u,%llu\n", mw, mh, r.mirrorSamples, levels, bytes);
        }
    }
    void finish(Renderer &r, const Grid &grid) {
        constexpr auto target = D3D12_RESOURCE_STATE_RENDER_TARGET;
        constexpr auto src = D3D12_RESOURCE_STATE_RESOLVE_SOURCE, dst = D3D12_RESOURCE_STATE_RESOLVE_DEST;
        r.endTarget();
        r.transition(reflected.p, target, src);
        r.transition(mirror.p, sample, dst, 0);
        r.cmd->ResolveSubresource(mirror.p, 0, reflected.p, 0, scene);
        r.transition(reflected.p, src, target);
        r.transition(mirror.p, dst, read, 0);
        r.flow.mirrorMips = levels > 1;
        if (r.flow.mirrorMips)
            r.recordStep(StepMirrorMips);
        grid.reduceMips(r, mirror.p, levels, gpu::view::mirrorMips, mw, mh);
    }
};
} // namespace shore
