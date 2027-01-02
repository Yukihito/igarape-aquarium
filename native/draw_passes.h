#pragma once
#include <stdbool.h>
#include <assert.h>

// Graphics only. Texture allocation, resolves and shader names stay native.
// The draw target determines the format, MSAA family and depth convention.
typedef enum {
    TargetShadow, TargetMirror, TargetStreet, TargetRoad, TargetMembranes,
    TargetTracks, TargetShafts, TargetLens, TargetScreen, TargetSpecimen, TargetGlow,
    TargetCount
} DrawTarget;
typedef enum { NoColor, HalfRGBA, HalfRG, HalfRed, ScreenBGRA } DrawColor;
typedef enum { SingleSample, SceneSamples, MirrorSamples } DrawSamples;
typedef enum { NoDepth, ForwardZ, ReversedZ } DrawZ;
typedef struct {
    DrawTarget target;
    DrawColor color;
    DrawSamples samples;
    DrawZ z;
} DrawAttachment;

static const DrawAttachment attachments[] = {
    {TargetShadow,    NoColor,    SingleSample, ForwardZ},
    {TargetMirror,    HalfRGBA,   MirrorSamples, ReversedZ},
    {TargetStreet,    HalfRGBA,   SceneSamples, ReversedZ},
    {TargetRoad,      HalfRGBA,   SceneSamples, ReversedZ},
    {TargetMembranes, HalfRG,     SingleSample, NoDepth},
    {TargetTracks,    HalfRed,    SingleSample, NoDepth},
    {TargetShafts,    HalfRG,     SingleSample, NoDepth},
    {TargetLens,      HalfRGBA,   SingleSample, NoDepth},
    {TargetScreen,    ScreenBGRA, SingleSample, NoDepth},
    {TargetSpecimen,  ScreenBGRA, SceneSamples, ForwardZ},
    {TargetGlow,      HalfRGBA,   SingleSample, NoDepth},
};

typedef enum {
    PassSun, PassLeafSun, PassWideSun, PassWideLeaf, PassMirror, PassLeafMirror, PassSky, PassWorld, PassLeafWorld,
    PassBakeRoad, PassLitRoad, PassLiveRoad, PassWings, PassSediment, PassMembranes,
    PassFootprints, PassShafts, PassWater, PassWaterLens, PassDevelop,
    PassBackdrop, PassSpecimenShadow, PassSolid, PassFilm,
    // D3D12 splits animal geometry from the street, draws the sun into a
    // render target and optionally displays three intermediate water images.
    PassAnimalShadow, PassBody, PassHighlights, PassDry, PassColumn, PassDistance,
    PassCount
} DrawPass;
typedef enum { DepthOff, DepthWrite, DepthRead } DrawDepth;
typedef enum { ReplaceColor, AddColor, OverRGB, OverRGBA } DrawBlend;
typedef enum { MeshVertices, GeneratedVertices } DrawInput;
typedef struct {
    DrawPass pass;
    DrawTarget target;
    DrawDepth depth;
    DrawBlend blend;
    DrawInput input;
} DrawRule;

static const DrawRule drawRules[] = {
    {PassSun,            TargetShadow,    DepthWrite, ReplaceColor, MeshVertices},
    {PassLeafSun,        TargetShadow,    DepthWrite, ReplaceColor, MeshVertices},
    {PassWideSun,        TargetShadow,    DepthWrite, ReplaceColor, MeshVertices},
    {PassWideLeaf,       TargetShadow,    DepthWrite, ReplaceColor, MeshVertices},
    {PassMirror,         TargetMirror,    DepthWrite, ReplaceColor, MeshVertices},
    {PassLeafMirror,     TargetMirror,    DepthWrite, ReplaceColor, MeshVertices},
    {PassSky,            TargetStreet,    DepthOff,   ReplaceColor, GeneratedVertices},
    {PassWorld,          TargetStreet,    DepthWrite, ReplaceColor, MeshVertices},
    {PassLeafWorld,      TargetStreet,    DepthWrite, ReplaceColor, MeshVertices},
    {PassBakeRoad,       TargetRoad,      DepthWrite, ReplaceColor, MeshVertices},
    {PassLitRoad,        TargetStreet,    DepthWrite, ReplaceColor, MeshVertices},
    {PassLiveRoad,       TargetStreet,    DepthWrite, ReplaceColor, MeshVertices},
    {PassWings,          TargetStreet,    DepthRead,  OverRGB,      MeshVertices},
    {PassSediment,       TargetStreet,    DepthRead,  OverRGB,      GeneratedVertices},
    {PassMembranes,      TargetMembranes, DepthOff,   AddColor,     MeshVertices},
    {PassFootprints,     TargetTracks,    DepthOff,   AddColor,     GeneratedVertices},
    {PassShafts,         TargetShafts,    DepthOff,   ReplaceColor, GeneratedVertices},
    {PassWater,          TargetScreen,    DepthOff,   ReplaceColor, GeneratedVertices},
    {PassWaterLens,      TargetLens,      DepthOff,   ReplaceColor, GeneratedVertices},
    {PassDevelop,        TargetScreen,    DepthOff,   ReplaceColor, GeneratedVertices},
    {PassBackdrop,       TargetSpecimen,  DepthOff,   ReplaceColor, GeneratedVertices},
    {PassSpecimenShadow, TargetShadow,    DepthWrite, ReplaceColor, MeshVertices},
    {PassSolid,          TargetSpecimen,  DepthWrite, ReplaceColor, MeshVertices},
    {PassFilm,           TargetSpecimen,  DepthRead,  OverRGBA,     MeshVertices},
    {PassAnimalShadow,   TargetShadow,    DepthWrite, ReplaceColor, MeshVertices},
    {PassBody,           TargetStreet,    DepthWrite, ReplaceColor, MeshVertices},
    {PassHighlights,     TargetGlow,      DepthOff,   ReplaceColor, GeneratedVertices},
    {PassDry,            TargetScreen,    DepthOff,   ReplaceColor, GeneratedVertices},
    {PassColumn,         TargetScreen,    DepthOff,   ReplaceColor, GeneratedVertices},
    {PassDistance,       TargetScreen,    DepthOff,   ReplaceColor, GeneratedVertices},
};

static_assert(sizeof(attachments)/sizeof(attachments[0]) == TargetCount, "Missing draw target");
static_assert(sizeof(drawRules)/sizeof(drawRules[0]) == PassCount, "Missing draw rule");

static inline float drawClearDepth(DrawTarget target) {
    return attachments[target].z == ReversedZ ? 0.f : 1.f;
}

static inline bool validDrawRule(DrawPass pass, DrawRule r) {
    if (r.pass != pass || (unsigned)r.target >= TargetCount) return false;
    DrawAttachment a = attachments[r.target];
    if (a.target != r.target || (a.z == NoDepth && r.depth != DepthOff)) return false;
    if (pass == PassWings || pass == PassSediment)
        return r.target == TargetStreet && r.blend == OverRGB && r.depth == DepthRead;
    if (pass == PassFilm)
        return r.target == TargetSpecimen && r.blend == OverRGBA && r.depth == DepthRead;
    if (pass == PassMembranes || pass == PassFootprints)
        return r.target == (pass == PassMembranes ? TargetMembranes : TargetTracks) && r.blend == AddColor;
    if (r.blend != ReplaceColor) return false;
    if (pass == PassSky || pass == PassBackdrop)
        return r.target == (pass == PassSky ? TargetStreet : TargetSpecimen) && r.depth == DepthOff;
    return r.depth == (a.z == NoDepth ? DepthOff : DepthWrite);
}

// In street MSAA samples alpha is signed height relative to the waterline.
// Any overlay must preserve BOTH height and the nearest opaque depth.
static inline bool keepsStreetHeight(DrawRule r, bool writesAlpha, bool writesZ) {
    return r.target != TargetStreet || r.blend == ReplaceColor || (!writesAlpha && !writesZ);
}
