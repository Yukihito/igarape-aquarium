// Shared arithmetic is compiled directly by Metal and Shader Model 5.
// Keep stage signatures, resources and sampler states in their native files.
// Matrix constructors below list basis vectors. Metal stores them in columns,
// HLSL in rows, so applying the same map reverses the operands of mul.
#ifdef __METAL_VERSION__
#define AQUA_CONST constant
#define AQUA_FRAME constant AquaFrame&
#define AQUA_INOUT(T) thread T&
#define AQUA_IMAGE texture2d<float>
#define AQUA_DEPTH depth2d<float>
#define AQUA_HALF_IMAGE texture2d<half>
#define AQUA_VOLUME texture3d<half>
#define applyBasis(basis, v) ((basis) * (v))
#else
#define AQUA_CONST static const
#define AQUA_FRAME AquaFrame
#define AQUA_INOUT(T) inout T
#define AQUA_IMAGE Texture2D
#define AQUA_DEPTH Texture2D<float>
#define AQUA_HALF_IMAGE Texture2D
#define AQUA_VOLUME Texture3D
#define applyBasis(basis, v) mul((v), (basis))
#define mix lerp
#define fract frac
#define dfdx ddx
#define dfdy ddy
#endif
