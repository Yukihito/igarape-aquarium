// 4K high preset only. Match every contributor to the filtered colour.
bool sameSurface(float2 uv, uint wanted) {
    float2 size = mapSize(sceneColor);
    float2 texel = uv * size - .5;
    int2 base = int2(floor(texel));
    float2 fxy = frac(texel);
    uint different = 0;
    [unroll] for (uint b = 0; b < 4; b++) {
        int2 offset = int2(b & 1u, b >> 1);
        float2 w = lerp(1. - fxy, fxy, float2(offset));
        if (w.x * w.y > 0.) {
            int2 p = clamp(base + offset, int2(0, 0), int2(size) - 1);
            [unroll] for (uint j = 0; j < 4; j++)
                different |= surfaceIDs.Load(p, j) ^ wanted;
        }
    }
    return different == 0;
}
