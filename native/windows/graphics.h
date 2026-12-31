#pragma once
#include "../draw_passes.h"

static DXGI_FORMAT drawFormat(DrawTarget target) {
    switch (attachments[target].color) {
    case NoColor: return DXGI_FORMAT_UNKNOWN;
    case HalfRGBA: return DXGI_FORMAT_R16G16B16A16_FLOAT;
    case HalfRG: return DXGI_FORMAT_R16G16_FLOAT;
    case HalfRed: return DXGI_FORMAT_R16_FLOAT;
    case ScreenBGRA: return screen;
    }
    fail("draw format", E_INVALIDARG);
    return DXGI_FORMAT_UNKNOWN;
}

static UINT colorSlot(DrawTarget target) {
    switch (target) {
    case TargetStreet:
    case TargetSpecimen: return gpu::rtv::world;
    case TargetMirror: return gpu::rtv::mirror;
    case TargetRoad: return gpu::rtv::road;
    case TargetMembranes: return gpu::rtv::membranes;
    case TargetTracks: return gpu::rtv::tracks;
    case TargetShafts: return gpu::rtv::shafts;
    case TargetLens: return gpu::rtv::film;
    case TargetScreen: return gpu::rtv::display;
    case TargetGlow: return gpu::rtv::glow;
    default: fail("missing color target", E_INVALIDARG);
    }
    return 0;
}

// Start from zero for every PSO. In particular, an additive pass cannot
// inherit a write mask or a depth comparison from the preceding PSO.
static D3D12_GRAPHICS_PIPELINE_STATE_DESC graphicsDesc(DrawPass pass, UINT samples, UINT mirrorSamples) {
    const auto rule = drawRules[pass];
    if (!validDrawRule(pass, rule))
        fail("draw rule", E_INVALIDARG);
    const auto a = attachments[rule.target];
    D3D12_GRAPHICS_PIPELINE_STATE_DESC d = {};
    d.RasterizerState.FillMode = D3D12_FILL_MODE_SOLID;
    d.RasterizerState.CullMode = D3D12_CULL_MODE_NONE;
    d.RasterizerState.DepthClipEnable = TRUE;
    d.SampleMask = UINT_MAX;
    d.PrimitiveTopologyType = D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE;
    if (rule.input == MeshVertices)
        d.InputLayout = {layout, UINT(sizeof(layout) / sizeof(layout[0]))};
    d.SampleDesc.Count = a.samples == SceneSamples ? samples : a.samples == MirrorSamples ? mirrorSamples : 1;
    d.NumRenderTargets = a.color != NoColor;
    d.RTVFormats[0] = drawFormat(rule.target);
    if (a.z != NoDepth) {
        d.DSVFormat = depth;
        auto &z = d.DepthStencilState;
        z.DepthEnable = rule.depth != DepthOff;
        z.DepthWriteMask = rule.depth == DepthWrite ? D3D12_DEPTH_WRITE_MASK_ALL : D3D12_DEPTH_WRITE_MASK_ZERO;
        z.DepthFunc = a.z == ReversedZ ? D3D12_COMPARISON_FUNC_GREATER_EQUAL : D3D12_COMPARISON_FUNC_LESS_EQUAL;
    }
    auto &b = d.BlendState.RenderTarget[0];
    b.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL;
    if (rule.blend != ReplaceColor) {
        const bool add = rule.blend == AddColor;
        b.BlendEnable = TRUE;
        b.BlendOp = b.BlendOpAlpha = D3D12_BLEND_OP_ADD;
        b.SrcBlend = add ? D3D12_BLEND_ONE : D3D12_BLEND_SRC_ALPHA;
        b.DestBlend = add ? D3D12_BLEND_ONE : D3D12_BLEND_INV_SRC_ALPHA;
        b.SrcBlendAlpha = D3D12_BLEND_ONE;
        b.DestBlendAlpha = b.DestBlend;
        if (rule.blend == OverRGB) {
            b.RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_RED | D3D12_COLOR_WRITE_ENABLE_GREEN |
                                      D3D12_COLOR_WRITE_ENABLE_BLUE;
            b.SrcBlendAlpha = D3D12_BLEND_ZERO;
            b.DestBlendAlpha = D3D12_BLEND_ONE;
        }
    }
    if (!keepsStreetHeight(rule, b.RenderTargetWriteMask & D3D12_COLOR_WRITE_ENABLE_ALPHA,
                           d.DepthStencilState.DepthWriteMask == D3D12_DEPTH_WRITE_MASK_ALL))
        fail("street height or depth overwritten", E_INVALIDARG);
    return d;
}

struct DrawProgram {
    DrawPass pass;
    const char *vertex, *pixel;
    bool diagnostic = false;
};

// One entry per unique function within a single source and profile. These
// blobs are needed only until the last PSO in this batch has been created.
struct CompiledStage {
    const char *name = nullptr;
    Ref<ID3DBlob> bytes;
};
static D3D12_SHADER_BYTECODE shaderCode(CompiledStage (&entries)[PassCount], const char *source,
                                       const char *name, const char *profile) {
    if (!name)
        return {};
    for (auto &entry : entries) {
        if (!entry.name) {
            compile(source, name, profile, entry.bytes);
            entry.name = name;
        }
        if (!strcmp(name, entry.name))
            return {entry.bytes->GetBufferPointer(), entry.bytes->GetBufferSize()};
    }
    fail("too many draw programs", E_INVALIDARG);
    return {};
}
