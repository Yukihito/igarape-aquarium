#include "shore_history.h"
#include <assert.h>

// Run the same decisions as the encoders, without allocating any GPU resources.
static void sky_rotation(void) {
    ShoreHistory h = emptyShoreHistory();
    AquaFrame f = {};
    SkyUpdate sky = planSky(&h, &f);
    assert(sky.fresh && sky.reset && sky.start == 0 && sky.end == 8);
    assert(f.focus[0] == 0.f && f.focus[1] == 2.f);
    sky = planSky(&h, &f);
    assert(!sky.fresh && !sky.reset && sky.start == sky.end);
    f.eyeTime[3] = 1.9f;
    ShoreHistory cancelled = h;
    sky = planSky(&cancelled, &f);
    assert(!sky.reset && sky.start == 8 && sky.end == DomeSize);

    f.eyeTime[3] = 2.f;
    ShoreHistory complete = cancelled;
    sky = planSky(&complete, &f);
    assert(!sky.reset && sky.start == 0 && sky.end == 8 && complete.skyEpoch == 1);
    // Same time, but the last strip never made it to the queue.
    sky = planSky(&h, &f);
    assert(!sky.fresh && sky.reset && sky.start == 0 && sky.end == 8);
    f.eyeTime[3] = 3.95f;
    assert(planSky(&h, &f).end == DomeSize);
    f.eyeTime[3] = 6.25f;
    assert(planSky(&h, &f).reset && f.focus[0] == .125f);
    f.eyeTime[3] = 0.f;
    assert(planSky(&h, &f).reset);
}

static void pavement(void) {
    ShoreHistory h = emptyShoreHistory();
    AquaFrame f = {};
    assert(!validShoreCache(&h,true));
    planSky(&h,&f);
    updateTracks(&h,0.f);
    assert(validShoreCache(&h,true)==WorldCache);
    f.eyeTime[1] = 1.f;
    f.upTan[3] = .5f;
    for (int i = 0; i < 8; ++i) {
        f.eyeTime[3] = i / 60.f;
        assert(planRoad(&h, &f, false, true) == RoadLive);
    }
    ShoreHistory cancelled = h;
    assert(planRoad(&cancelled, &f, false, true) == RoadBake);
    roadBaked(&cancelled);
    assert(planRoad(&h, &f, false, true) == RoadBake);
    // Optional target unavailable: a submitted live fallback is not a bake.
    assert(planRoad(&h, &f, false, true) == RoadBake);
    roadBaked(&h);
    assert(validShoreCache(&h,false)==WorldCache);
    assert(validShoreCache(&h,true)==(WorldCache|ViewCache));
    f.light[3] = .1f;
    f.focus[0] = .5f;
    assert(planRoad(&h, &f, false, true) == RoadReuse);
    ShoreHistory copy = h;
    assert(planRoad(&copy, &f, true, true) == RoadLive && !copy.stillFrames);
    copy = h;
    assert(planRoad(&copy, &f, false, false) == RoadLive && !copy.stillFrames);
    float *keys[] = {f.eyeTime, f.forward, f.upTan, f.rightAspect, f.light};
    for (unsigned i = 0; i < sizeof(keys)/sizeof(*keys); ++i) {
        copy = h;
        *keys[i] = .0000001f;
        assert(planRoad(&copy, &f, false, true) == RoadLive && !copy.stillFrames);
        *keys[i] = 0.f;
    }
    f.forward[1] = .6f;
    for (int i = 0; i < 15; ++i) assert(planRoad(&h, &f, false, true) == RoadLive);
}

static void clocks_and_resize(void) {
    ShoreHistory h = emptyShoreHistory(), next = h;
    AquaFrame f = {};
    assert(updateTracks(&next, 0.f));
    next.patches[0][0] = 1.f;
    assert(planMeter(&next, 0.f).fresh);
    // Discard the first frame and try again.
    assert(h.patches[0][0] == 0.f && updateTracks(&h, 0.f));
    MeterUpdate eye = planMeter(&h, 0.f);
    assert(eye.fresh && eye.blend == 1.f);
    h.patches[0][0] = 2.f;
    planSky(&h, &f);
    roadBaked(&h);
    assert(validShoreCache(&h,false)==WorldCache);
    assert(validShoreCache(&h,true)==(WorldCache|ViewCache));
    discardRoad(&h);
    assert(validShoreCache(&h,true)==WorldCache);
    assert(planRoad(&h, &f, false, true) == RoadLive);
    assert(!updateTracks(&h, .124f) && h.patches[0][0] == 2.f);
    SkyUpdate sky = planSky(&h, &f);
    assert(!sky.reset && sky.start == sky.end);
    eye = planMeter(&h, 1.f / 60.f);
    assert(!eye.fresh && eye.blend > .13f && eye.blend < .15f);
    assert(updateTracks(&h, .125f) && h.printTick == 1);
    assert(updateTracks(&h, 0.f) && h.printTick == 0);
}

static void fixed_sun(void) {
    ShoreHistory h = emptyShoreHistory();
    AquaFrame f = {};
    f.light[1] = 1.f;
    ShoreHistory cancelled = h;
    assert(updateStreetSun(&cancelled, &f));
    assert(updateStreetSun(&h, &f));
    discardRoad(&h);
    f.eyeTime[0] = 3.f;
    f.lightRight[3] = 1.05f;
    f.light[3] = .5f;
    assert(!updateStreetSun(&h, &f));
    f.eyeTime[3] = .017f;
    assert(updateStreetSun(&h, &f));
    assert(!updateStreetSun(&h, &f));
    f.eyeTime[3] = 0.f;
    assert(updateStreetSun(&h, &f));
    f.light[0] = .15f;
    assert(updateStreetSun(&h, &f));
}

int main(void) {
    fixed_sun();
    sky_rotation();
    pavement();
    clocks_and_resize();
}
