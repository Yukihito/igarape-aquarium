#pragma once
#include "scene.h"
#include "metal_draw.h"

typedef struct {
    AquaView view;
    DrawPass solid, leaves;
    const char *label;
} ShorePass;

// The reflection and the direct view sample the shadow map.
static const ShorePass scenePasses[] = {
    {AquaViewShadow, PassSun,    PassLeafSun,    "shadow"},
    {AquaViewMirror, PassMirror, PassLeafMirror, "reflection"},
    {AquaViewWorld,  PassWorld,  PassLeafWorld,  "scene"},
};
