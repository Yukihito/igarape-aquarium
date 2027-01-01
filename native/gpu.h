// Compiled by both Clang and Metal. The embedded shader starts with this
// header followed by the checks generated from the Rust transfer types.
#ifdef __METAL_VERSION__
#include <metal_stdlib>
using namespace metal;
typedef packed_float2 AquaFloat2;
typedef packed_float3 AquaFloat3;
typedef float4 AquaFloat4;
#else
typedef float AquaFloat2[2];
typedef float AquaFloat3[3];
typedef float AquaFloat4[4] __attribute__((aligned(16)));
#endif

typedef struct {
    AquaFloat3 position, normal;
    AquaFloat2 uv;
    float material, animal;
    AquaFloat3 tint;
    float motion;
    AquaFloat2 jawGill;
} AquaVertex;

typedef struct {
    // forward.w selects a plant in the guide. Zero keeps normal lighting.
    AquaFloat4 eyeTime, rightAspect, upTan, forward;
    // light.xyz points to the source, light.w selects white (1) or evening (0).
    // lightRight.w skips the air before the shaft volume in the exterior view.
    AquaFloat4 light, lightRight, lightUp;
    // Far band edge and aperture, near band edge and aperture (image heights).
    AquaFloat4 focus;
} AquaFrame;

typedef struct { AquaFloat4 center, attitude, breathing, pelvic, gaze; } AquaPose;

// Reduction factors for the two light diffusion buffers.
enum { AquaBloomBlock = 4, AquaBloomScale = 3 };

enum { AquaBehindShell, AquaForeground, AquaDistantDetail };

enum { AquaNoPlant, AquaSuperRed, AquaRepens, AquaBacopa, AquaSword, AquaTenellus, AquaRibbon };

enum { AquaCrawlers = 8, AquaTips = 32, AquaPlateCount = 9, AquaProbes = 4, AquaProbeNodes = 5 };
typedef struct { AquaFloat4 tips[AquaCrawlers][AquaTips]; } AquaFeet;
typedef struct {
    AquaFloat4 frames[AquaCrawlers][AquaPlateCount];
    AquaFloat4 probes[AquaCrawlers][AquaProbes][AquaProbeNodes];
} AquaPlates;

enum { AquaContactHz = 8, AquaTrackSeconds = 30, AquaTrackTile = 768, AquaTrackColumns = 4 };
typedef struct { AquaFloat4 site, cut; } AquaImprint;

// GPU-only table shared by the wind grid and direct wave evaluation.
enum { AquaGustSlots = 6, AquaPacketsPerGust = 10 };
enum { AquaBeamTile = 16 };
typedef struct {
    AquaFloat2 direction;
    float k, phase;
    AquaFloat2 rotation;
    float angle, change;
} AquaWindPacket;

enum { AquaSwimWakes = 3, AquaWakeArcs = 8 };
typedef struct {
    AquaFloat4 body, axis;
    AquaFloat4 arcs[AquaWakeArcs], rays[AquaWakeArcs];
} AquaWake;

enum { AquaBellyStations = 5 };
typedef struct {
    AquaFloat4 center, belly[AquaBellyStations];
} AquaSwimmerShadow;

enum { AquaSiltCapacity = 60, AquaMotesPerSite = 48 };
typedef struct {
    AquaFloat4 origin, axis, floor, load;
} AquaPlume;

// Per-swimmer bounds and [first,end) indices, then nonempty lobe centres.
// Split off the shape array to keep both Metal inline arguments under 4 KiB.
enum { AquaSiltLobes = 240 };
typedef struct {
    AquaFloat4 lower[AquaSwimWakes], upper[AquaSwimWakes];
    AquaFloat4 centers[AquaSiltLobes];
} AquaSiltCloud;

enum { AquaSplashes = 8, AquaWaveCount = 8 };
// Asase pairs splashes/trains by footfall. Its ring stores the step
// count, bounding circle centre (x,z) and squared radius in world space.
typedef struct {
    AquaFloat4 trains[AquaWaveCount]; // k.xz, phase at origin, peak slope
    AquaFloat4 ring; // radial k, angular frequency, group speed, spare
    AquaFloat4 splashes[AquaSplashes]; // entry.xz, age, grain radius
} AquaWaves;
enum { AquaLegs = 6, AquaJoints = 4, AquaFeelers = 4, AquaFeelerNodes = 21 };
typedef struct {
    AquaFloat4 walking[AquaLegs][AquaJoints];
    AquaFloat4 feeding[2];
    AquaFloat4 feelers[AquaFeelers][AquaFeelerNodes];
} AquaShrimpRig;
