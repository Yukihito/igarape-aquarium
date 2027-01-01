#pragma once
// The two D3D12 packets assembled from the Rust-checked scene and tracks.
// These declarations also supply the HLSL fields for b2 and b3.
struct ContactFrame {
    AquaWaves steps;
    AquaWake wakes[AquaSwimWakes];
};
struct BedFrame {
    AquaSwimmerShadow swimmers[AquaSwimWakes];
    AquaFloat4 patches[AquaCrawlers];
    AquaFloat4 printTime;
    AquaPlume plumes[AquaSiltCapacity];
    AquaSiltCloud mud;
    AquaFloat4 mudShape[AquaSiltLobes];
};
static_assert(sizeof(ContactFrame) == sizeof(AquaWaves) + sizeof(AquaWake) * AquaSwimWakes);
static_assert(sizeof(BedFrame) == 16 * (AquaSwimWakes * (1 + AquaBellyStations)
                                       + AquaCrawlers + 1 + 4 * AquaSiltCapacity
                                       + 2 * AquaSwimWakes + 2 * AquaSiltLobes));
