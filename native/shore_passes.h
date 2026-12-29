#pragma once
#import <Metal/Metal.h>
#include "scene.h"

static const MTLPixelFormat hdr = MTLPixelFormatRGBA16Float;
static const MTLPixelFormat depth = MTLPixelFormatDepth32Float;
static const MTLPixelFormat screen = MTLPixelFormatBGRA8Unorm;

typedef enum {
    Sun, LeafSun, Mirror, LeafMirror, Sky, World, LeafWorld,
    BakeRoad, LitRoad, LiveRoad, Wings, Sediment, Membranes, Footprints,
    Shafts, Water, WaterLens, Develop, Stages
} ShoreStage;

typedef enum { SingleSample, SceneSamples, MirrorSamples } ShoreSamples;
// Sky shares the scene attachment but draws before depth testing is enabled.
typedef enum { NoDepth, DepthAttached, ShadowWrite, SceneWrite, SceneRead } ShoreDepth;
typedef enum { ReplaceColor, AddColor, OverRGB } ShoreBlend;
typedef struct {
    const char *vertex, *fragment;
    MTLPixelFormat color;
    ShoreDepth depth;
    ShoreSamples samples;
    ShoreBlend blend;
} ShorePipeline;

static const ShorePipeline pipelines[Stages] = {
    [Sun]        = {"sunVertex",      NULL,            MTLPixelFormatInvalid, ShadowWrite, SingleSample, ReplaceColor},
    [LeafSun]    = {"leafSunVertex",  "leafShadow",    MTLPixelFormatInvalid, ShadowWrite, SingleSample, ReplaceColor},
    [Mirror]     = {"mirrorVertex",   "surface",       hdr, SceneWrite,    MirrorSamples, ReplaceColor},
    [LeafMirror] = {"mirrorVertex",   "leafMirror",    hdr, SceneWrite,    MirrorSamples, ReplaceColor},
    [Sky]        = {"fullScreen",     "sky",           hdr, DepthAttached, SceneSamples,  ReplaceColor},
    [World]      = {"worldVertex",    "surface",       hdr, SceneWrite,    SceneSamples,  ReplaceColor},
    [LeafWorld]  = {"worldVertex",    "leafWorld",     hdr, SceneWrite,    SceneSamples,  ReplaceColor},
    [BakeRoad]   = {"worldVertex",    "bakeRoad",      hdr, SceneWrite,    SceneSamples,  ReplaceColor},
    [LitRoad]    = {"worldVertex",    "litRoad",       hdr, SceneWrite,    SceneSamples,  ReplaceColor},
    [LiveRoad]   = {"worldVertex",    "liveRoad",      hdr, SceneWrite,    SceneSamples,  ReplaceColor},
    [Wings]      = {"worldVertex",    "surface",       hdr, SceneRead,     SceneSamples,  OverRGB},
    [Sediment]   = {"siltVertex",     "siltFragment",  hdr, SceneRead,     SceneSamples,  OverRGB},
    [Membranes]  = {"membraneVertex", "membraneDepth", MTLPixelFormatRG16Float, NoDepth, SingleSample, AddColor},
    [Footprints] = {"printVertex",    "printRelief",   MTLPixelFormatR16Float,  NoDepth, SingleSample, AddColor},
    [Shafts]     = {"fullScreen",     "shafts",        MTLPixelFormatRG16Float, NoDepth, SingleSample, ReplaceColor},
    [Water]      = {"fullScreen",     "water",         screen, NoDepth, SingleSample, ReplaceColor},
    [WaterLens]  = {"fullScreen",     "water",         hdr,    NoDepth, SingleSample, ReplaceColor},
    [Develop]    = {"fullScreen",     "develop",       screen, NoDepth, SingleSample, ReplaceColor},
};

typedef struct {
    AquaView view;
    ShoreStage solid, leaves;
    const char *label;
} ShorePass;

// The reflection and the direct view sample the shadow map.
static const ShorePass scenePasses[] = {
    {AquaViewShadow, Sun,    LeafSun,    "shadow"},
    {AquaViewMirror, Mirror, LeafMirror, "reflection"},
    {AquaViewWorld,  World,  LeafWorld,  "scene"},
};
