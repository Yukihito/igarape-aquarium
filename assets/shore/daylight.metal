// Alpha stores height in metres. Put the sky at the cloud base so the
// MSAA resolve also carries fractional sky coverage on wires and leaves.
constant float skyHeight=1100.;
fragment float4 sky(Screen in [[stage_in]],constant AquaFrame& f [[buffer(1)]],
                    texture2d<half> a [[texture(2)]],texture2d<half> b [[texture(3)]]) {
    return float4(skyLight(ray(in.uv,f),f,a,b),skyHeight);
}
