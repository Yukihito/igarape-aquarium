#pragma once
#include "shore_history.h"

// Freeze the simulation. Test a same-aspect resize (the pavement view key
// cannot detect it), odd dimensions, then a return to the original size.
typedef struct {
    unsigned w, h, count;
    int bake;
} SizeTrial;
static const SizeTrial sizeTrials[] = {
    {640,360,RoadDelay+2,RoadDelay},
    {672,378,RoadDelay+1,RoadDelay-1},
    {641,361,1,-1},
    {640,360,RoadDelay+2,RoadDelay}
};

static inline bool checkImports(SizeTrial trial, unsigned i, unsigned frame, const FrameFlow *flow) {
    bool baked = false;
    for (unsigned j=0;j<flow->count;j++) baked |= flow->order[j]==StepBake;
    unsigned expected = frame ? WorldCache : 0;
    if (trial.bake>=0 && (int)i>trial.bake) expected |= ViewCache;
    if (flow->imported==expected && baked==((int)i==trial.bake)) return true;
    fprintf(stderr,"Frame %u, %ux%u: imports %u (expected %u), bake %d\n",
            frame,trial.w,trial.h,flow->imported,expected,baked);
    return false;
}
