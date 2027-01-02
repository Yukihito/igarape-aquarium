#pragma once
#include <assert.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>

// Logical products of one frame. Several versions of the scene can occupy
// the same attachment. Static assets and transitions stay with each backend.
enum {
    ImgSky = 1u<<0, ImgTracks = 1u<<1, WindPackets = 1u<<2, PlantField = 1u<<3,
    WaveField = 1u<<4, ImgMembranes = 1u<<5, ImgShadow = 1u<<6,
    ImgMirror = 1u<<7, MirrorChain = 1u<<8, ImgRoad = 1u<<9,
    StreetBase = 1u<<10, StreetPaved = 1u<<11, StreetSamples = 1u<<12,
    SceneColor = 1u<<13, SceneDepth = 1u<<14, ImgAir = 1u<<15,
    MeterHistory = 1u<<16, SunImage = 1u<<17, SunChain = 1u<<18,
    LensImage = 1u<<19, StreetResult = 1u<<20, ExhibitSamples = 1u<<21,
    ExhibitResult = 1u<<22, FutureSky = 1u<<23
};

// The allocation can outlive its contents. Only completed, still valid
// cached images can skip a producer. Metering runs even with warm history.
enum {
    WorldCache = ImgSky|ImgTracks,
    ViewCache = ImgRoad,
    InternalHistory = FutureSky|MeterHistory,
    FixedWork = WindPackets|PlantField|WaveField|ImgMembranes|ImgShadow|SunImage|SunChain,
    ViewWork = ImgMirror|MirrorChain|StreetBase|StreetPaved|StreetSamples|SceneColor|
               SceneDepth|ImgAir|LensImage|ExhibitSamples,
    FrameOutput = StreetResult|ExhibitResult,
    AllProducts = (FutureSky << 1) - 1
};
static_assert((WorldCache|ViewCache|InternalHistory|FixedWork|ViewWork|FrameOutput) == AllProducts,
              "Missing image lifetime");
static_assert(WorldCache+ViewCache+InternalHistory+FixedWork+ViewWork+FrameOutput == AllProducts,
              "Overlapping image lifetimes");

// Stable columns in IGARAPE_GPU_STAGES. Metal can order independent work
// differently and does not issue a timestamp for each of these groups.
typedef enum {
    TimePrepare, TimeShadow, TimeMirror, TimeBake, TimeStreet, TimePavement,
    TimeDetail, TimeResolve, TimeFilm, TimeCount
} FrameGroup;
static const char *const frameGroupNames[] = {
    "prepare", "shadow", "mirror", "bake", "street", "pavement", "detail", "resolve", "film"
};
static_assert(sizeof(frameGroupNames)/sizeof(*frameGroupNames)==TimeCount, "Missing timing label");

typedef enum {
    StepSky, StepSkyRows, StepTracks, StepPackets, StepPlants, StepWaves, StepMembranes,
    StepShadow, StepMirror, StepMirrorMips, StepBake, StepStreet, StepLive, StepCached,
    StepDetail, StepResolve, StepAir, StepMeter, StepSun, StepBloom, StepWater,
    StepWaterLens, StepDevelop, StepExhibitShadow, StepExhibit, StepExhibitResolve, StepCount
} FrameStep;

typedef struct {
    FrameStep id;
    const char *label;
    FrameGroup group;
    uint32_t reads, writes;
} FrameAccess;

// Each row describes work, not its position in a schedule. Ordered batches
// inside a render encoder (notably detail, foliage, silt, fins) stay together.
static const FrameAccess frameAccess[] = {
    {StepSky,           "sky",                TimePrepare,  0, ImgSky|FutureSky},
    {StepSkyRows,       "sky rows",           TimePrepare,  0, FutureSky},
    {StepTracks,        "footprints",         TimePrepare,  0, ImgTracks},
    {StepPackets,       "wind",               TimePrepare,  0, WindPackets},
    {StepPlants,        "plant wind",         TimePrepare,  0, PlantField},
    {StepWaves,         "wave grid",          TimePrepare,  WindPackets, WaveField},
    {StepMembranes,     "membranes",          TimePrepare,  0, ImgMembranes},
    // ImgShadow publishes both the local depth and the fixed street depth together.
    {StepShadow,        "shadow",             TimeShadow,   PlantField, ImgShadow},
    {StepMirror,        "reflection",         TimeMirror,   PlantField|ImgShadow|ImgSky, ImgMirror},
    {StepMirrorMips,    "reflection mipmaps", TimeMirror,   ImgMirror, MirrorChain},
    {StepBake,          "bakeRoad",           TimeBake,     PlantField, ImgRoad},
    {StepStreet,        "scene",              TimeStreet,   ImgShadow|ImgSky|PlantField, StreetBase},
    {StepLive,          "live pavement",      TimePavement, StreetBase, StreetPaved},
    {StepCached,        "cached pavement",    TimePavement, StreetBase|ImgRoad, StreetPaved},
    {StepDetail,        "detail",             TimeDetail,   StreetPaved|ImgShadow|PlantField|ImgSky, StreetSamples},
    {StepResolve,       "resolve",            TimeResolve,  StreetSamples, SceneColor|SceneDepth},
    {StepAir,           "light shafts",       TimeFilm,     ImgShadow|ImgSky|SceneDepth, ImgAir},
    {StepMeter,         "adaptation",         TimeFilm,     SceneColor|SceneDepth|ImgMirror, MeterHistory},
    {StepSun,           "highlights",         TimeFilm,     SceneColor, SunImage},
    {StepBloom,         "bloom mipmaps",      TimeFilm,     SunImage, SunChain},
    {StepWater,         "water",              TimeFilm,     SceneColor|SceneDepth, StreetResult},
    {StepWaterLens,     "water to lens",      TimeFilm,     SceneColor|SceneDepth, LensImage},
    {StepDevelop,       "lens",               TimeFilm,     LensImage, StreetResult},
    {StepExhibitShadow, "shadow",             TimeShadow,   0, ImgShadow},
    {StepExhibit,       "specimen",           TimeDetail,   ImgShadow, ExhibitSamples},
    {StepExhibitResolve,"specimen resolve",   TimeResolve,  ExhibitSamples, ExhibitResult},
};
static_assert(sizeof(frameAccess)/sizeof(*frameAccess)==StepCount, "Missing frame step");

typedef struct {
    bool waves, mirrorMips, sunlight, adaptation, lens, specimen;
    uint32_t validCache, imported;
    unsigned count;
    FrameStep order[StepCount];
} FrameFlow;

static inline void noteStep(FrameFlow *flow, FrameStep step) {
    if (flow->count < StepCount) flow->order[flow->count] = step;
    ++flow->count;
}

static inline FrameAccess stepAccess(const FrameFlow *flow, FrameStep step) {
    FrameAccess a = frameAccess[step];
    // The direct wave formula still needs the packets outside the grid.
    uint32_t waves = WindPackets | (flow->waves ? WaveField : 0);
    if (step == StepLive || step == StepCached)
        a.reads |= ImgShadow|ImgMembranes|ImgTracks|waves;
    if (step == StepStreet || step == StepDetail)
        a.reads |= ImgMembranes|waves;
    if (step == StepWater || step == StepWaterLens) {
        a.reads |= ImgSky|ImgShadow|ImgMembranes|ImgAir|ImgMirror|waves;
        if (flow->mirrorMips) a.reads |= MirrorChain;
        if (flow->sunlight) a.reads |= SunChain;
        if (flow->adaptation || flow->lens) a.reads |= MeterHistory;
    }
    return a;
}

typedef enum { FlowOK, BadStep, MissingInput, DuplicateOutput, MissingResult, UnusedOutput, ExpiredImage } FlowIssue;
typedef struct { FlowIssue issue; FrameStep step; uint32_t images; } FlowCheck;

static inline FlowCheck checkFlow(const FrameFlow *flow) {
    const FlowCheck bad = {BadStep, StepCount, 0};
    if (flow->count > StepCount) return bad;
    uint32_t allowed = flow->specimen ? 0 : flow->validCache & (WorldCache|ViewCache);
    if (flow->imported & ~allowed) {
        FlowCheck expired = {ExpiredImage, StepCount, flow->imported & ~allowed};
        return expired;
    }
    uint32_t available = flow->imported, pending = 0;
    for (unsigned i=0; i<flow->count; ++i) {
        FrameStep step = flow->order[i];
        if ((unsigned)step >= StepCount || frameAccess[step].id != step) return bad;
        if ((step == StepWater && flow->lens) ||
            ((step == StepWaterLens || step == StepDevelop) && !flow->lens)) return bad;
        FrameAccess a = stepAccess(flow, step);
        if (a.reads & ~available) {
            FlowCheck result = {MissingInput, step, a.reads & ~available};
            return result;
        }
        if (a.writes & available) {
            FlowCheck result = {DuplicateOutput, step, a.writes & available};
            return result;
        }
        pending = (pending & ~a.reads) | a.writes;
        available |= a.writes;
    }
    // Meter even with adaptation and depth of field off: the next frame
    // must have warm history if either effect is re-enabled.
    uint32_t needed = flow->specimen ? ExhibitResult : StreetResult|MeterHistory;
    if (needed & ~available) {
        FlowCheck result = {MissingResult, StepCount, needed & ~available};
        return result;
    }
    pending &= ~(needed|FutureSky);
    if (pending) {
        for (unsigned i=0; i<flow->count; ++i) {
            FrameStep step = flow->order[i];
            if (pending & frameAccess[step].writes) {
                FlowCheck result = {UnusedOutput, step, pending & frameAccess[step].writes};
                return result;
            }
        }
    }
    FlowCheck ok = {FlowOK, StepCount, 0};
    return ok;
}

static inline bool traceFrames(void) {
    const char *s = getenv("IGARAPE_PASS_TRACE");
    return s && s[0]=='1' && !s[1];
}

static inline void printImages(FILE *file, uint32_t mask) {
    static const char *const names[] = {
        "sky", "tracks", "packets", "plants", "waves", "membranes", "shadow",
        "mirror", "mirrorMips", "road", "street", "paved", "samples", "color",
        "depth", "shafts", "meter", "sun", "bloom", "lens", "display",
        "specimenSamples", "specimenDisplay", "nextSkyRows"
    };
    static_assert((1u << (sizeof(names)/sizeof(*names)-1)) == FutureSky, "Missing image label");
    for (unsigned i=0; i<sizeof(names)/sizeof(*names); ++i)
        if (mask & (1u<<i)) fprintf(file, " %s", names[i]);
}

// Validate only completed encodes, before committing the command buffer.
// A failed encoder may legitimately leave a partial frame.
static inline bool finishFlow(const FrameFlow *flow, bool trace) {
    FlowCheck c = checkFlow(flow);
    if (c.issue != FlowOK) {
        static const char *const errors[] = {"ok","invalid step","missing input","duplicate output",
                                             "missing result","unused output","expired image"};
        fprintf(stderr, "Frame: %s at %s:", errors[c.issue],
                c.step == StepCount ? "frame boundary" : frameAccess[c.step].label);
        printImages(stderr, c.images);
        fputc('\n', stderr);
        return false;
    }
    if (trace) {
        printf("flow,begin,imports,");
        printImages(stdout, flow->imported);
        putchar('\n');
        for (unsigned i=0; i<flow->count; ++i) {
            FrameAccess a = stepAccess(flow, flow->order[i]);
            printf("flow,%s,", a.label);
            printImages(stdout, a.reads);
            putchar(',');
            printImages(stdout, a.writes);
            putchar('\n');
        }
    }
    return true;
}
