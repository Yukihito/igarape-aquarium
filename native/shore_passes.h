#pragma once
#include "scene.h"
#include "metal_draw.h"
#include "frame_flow.h"

typedef struct {
    AquaView view;
    DrawPass solid, leaves;
    FrameStep step;
} ShorePass;

// The reflection and the direct view sample the shadow map.
static const ShorePass scenePasses[] = {
    {AquaViewShadow, PassSun,    PassLeafSun,    StepShadow},
    {AquaViewMirror, PassMirror, PassLeafMirror, StepMirror},
    {AquaViewWorld,  PassWorld,  PassLeafWorld,  StepStreet},
};
