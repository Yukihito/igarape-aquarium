#pragma once
#include "host.h"

namespace shore {
// Texture formats and common resource states of the street renderer.
constexpr DXGI_FORMAT scene = DXGI_FORMAT_R16G16B16A16_FLOAT;
constexpr auto write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
constexpr auto sample = D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE;
constexpr auto read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
constexpr auto rgba8 = DXGI_FORMAT_R8G8B8A8_UNORM;
constexpr State both = State(read | sample);
} // namespace shore
