#pragma once
#include "scene.h"
#include "frame_flow.h"
#include <math.h>
#include <string.h>

// Only keys and small CPU mirrors live here. Encode against a copy. Publish
// it together with shore_accept_view, or discard it on a cancelled frame.
enum { DomeSize = 2048, RoadDelay = 8 };
static const float SkyInterval = 2.f;

typedef struct {
    int skyEpoch;
    uint32_t rowsReady;
    int printTick;
    AquaFloat4 patches[AquaCrawlers];
    AquaFrame roadView;
    bool microOff;
    uint32_t stillFrames;
    bool metered;
    bool sunReady;
    float sunTime;
    AquaFloat3 sunDirection;
} ShoreHistory;

static inline ShoreHistory emptyShoreHistory(void) {
    ShoreHistory h = {};
    h.skyEpoch = h.printTick = -1;
    return h;
}

typedef struct {
    bool fresh, reset;
    uint32_t start, end;
} SkyUpdate;

// Two complete domes are sampled. A third is prepared in strips at least
// one maximum simulation step before rotation. Never rotate a partial map.
static inline SkyUpdate planSky(ShoreHistory *next, AquaFrame *f) {
    float clock = f->eyeTime[3] / SkyInterval;
    int epoch = (int)clock;
    f->focus[0] = clock - epoch;
    f->focus[1] = SkyInterval;
    bool fresh = next->skyEpoch < 0;
    bool change = epoch != next->skyEpoch;
    bool reset = fresh || (change && (epoch != next->skyEpoch + 1 || next->rowsReady != DomeSize));
    uint32_t start = change ? 0 : next->rowsReady;
    float progress = f->focus[0] * SkyInterval / (SkyInterval - .11f);
    uint32_t end = ((uint32_t)(progress * DomeSize) / 8 + 1) * 8;
    if (end > DomeSize) end = DomeSize;
    if (end < start) end = start;
    next->skyEpoch = epoch;
    next->rowsReady = end;
    SkyUpdate update = {fresh, reset, start, end};
    return update;
}

// The wide shadow covers the street in world space. A new camera,
// resolution or quality preset needs only the local map. Reuse the
// entire wide view on pause; while running, draw the actual wind pose.
static inline bool updateStreetSun(ShoreHistory *next, const AquaFrame *f) {
    if (next->sunReady && next->sunTime == f->eyeTime[3] &&
        !memcmp(next->sunDirection, f->light, sizeof(next->sunDirection))) return false;
    next->sunReady = true;
    next->sunTime = f->eyeTime[3];
    memcpy(next->sunDirection, f->light, sizeof(next->sunDirection));
    return true;
}

// Resize only discards the screen-space material. Keep the view key so
// reallocating at the same aspect can count as a stationary frame.
static inline void discardRoad(ShoreHistory *h) {
    h->stillFrames = 0;
}

// Snapshot before encoding. A texture that still exists after a failed
// bake is not proof that the GPU was ever asked to populate it.
static inline uint32_t validShoreCache(const ShoreHistory *h, bool hasRoad) {
    return (h->skyEpoch >= 0 ? ImgSky : 0) | (h->printTick >= 0 ? ImgTracks : 0) |
           (hasRoad && h->stillFrames == RoadDelay ? ImgRoad : 0);
}

typedef enum { RoadLive, RoadBake, RoadReuse } RoadAction;

// Exact match: even a slow pan must not drag a saved street along.
// eyeTime.w (clock) and light.w (grain) are not baked into the material.
static inline RoadAction planRoad(ShoreHistory *next, const AquaFrame *f, bool microOff, bool enabled) {
    const AquaFrame *v = &next->roadView;
    if (!enabled || f->forward[1] > f->upTan[3] || microOff != next->microOff ||
        memcmp(v->eyeTime, f->eyeTime, 3 * sizeof(float)) ||
        memcmp(v->forward, f->forward, sizeof(f->forward)) ||
        memcmp(v->rightAspect, f->rightAspect, sizeof(f->rightAspect)) ||
        memcmp(v->upTan, f->upTan, sizeof(f->upTan)) ||
        memcmp(v->light, f->light, 3 * sizeof(float))) {
        next->roadView = *f;
        next->microOff = microOff;
        discardRoad(next);
        return RoadLive;
    }
    if (next->stillFrames == RoadDelay) return RoadReuse;
    // Stay one short until a successful bake. Falling back to live drawing
    // is a valid frame and must retry the bake on the very next opportunity.
    if (next->stillFrames == RoadDelay - 1) return RoadBake;
    next->stillFrames++;
    return RoadLive;
}

static inline void roadBaked(ShoreHistory *next) {
    next->stillFrames = RoadDelay;
}

// Update patches and their texture together, even for an empty imprint list.
static inline bool updateTracks(ShoreHistory *next, float time) {
    int tick = (int)floorf(time * AquaContactHz);
    if (tick == next->printTick) return false;
    next->printTick = tick;
    return true;
}

typedef struct {
    bool fresh;
    float blend;
} MeterUpdate;

// Always meter, including when either display effect is disabled. Exposure
// uses scene time in adaptEye. Autofocus follows real time even on pause.
static inline MeterUpdate planMeter(ShoreHistory *next, float dt) {
    MeterUpdate update = {!next->metered, dt > 0.f ? 1.f - expf(-dt * 9.f) : 1.f};
    next->metered = true;
    return update;
}
