#pragma once
#include "scene.h"
#include <math.h>

// Project the four flap loads of experiment 15 into world space once per
// frame. Both renderers consume the same compact list of Gaussian lobes.
static inline float mudRamp(float x) {
    x = fminf(1.f, fmaxf(0.f, x));
    return x*x*(3.f-2.f*x);
}

static inline void packSuspension(const AquaShoreDraw *draw, AquaSiltCloud *cloud, AquaFloat4 *shape) {
    unsigned next = 0;
    for (unsigned id=0; id<AquaSwimWakes; ++id) {
        float *lo = cloud->lower[id], *hi = cloud->upper[id];
        lo[3] = (float)next;
        for (size_t i=0; i<draw->plumeCount; ++i) {
            const AquaPlume *p = &draw->plumes[i];
            // sediment::emission stores the swimmer above the low 16 tick bits.
            if (((unsigned)p->axis[2] >> 16) != id) continue;
            float age = p->origin[3], size = p->origin[2];
            if (age<=0.f || age>=3.f || size<=0.f) continue;
            float fade = mudRamp(age/.19f)*(1.f-mudRamp((age-.45f)/2.55f))/(1.f+1.3f*age);
            float reach = 1.f-expf(-2.95f*age);
            float rise = (1.f-expf(-4.8f*age))*(1.f-age*age/9.f);
            float radius = size*(.038f+.032f*reach+.014f*age);
            for (unsigned j=0; j<4; ++j) {
                float load = fminf(1.4f, p->load[j]);
                if (load*fade<.00001f) continue;
                float spread = reach*(.043f+.044f*load+.029f*p->axis[3]);
                float along = size*((j<2?.052f:-.059f)-.56f*spread);
                float side = size*((j<2?.064f:.055f)+spread)*(j%2?1.f:-1.f);
                float lift = (.016f+.033f*load+.020f*p->axis[3])*rise;
                float height = size*(.014f+.36f*lift+.009f*reach);
                float *c = cloud->centers[next], *k = shape[next];
                c[0] = p->origin[0]+along*p->axis[0]-side*p->axis[1];
                c[1] = p->floor[j]+size*(.002f+.67f*lift);
                c[2] = p->origin[1]+along*p->axis[1]+side*p->axis[0];
                c[3] = load*fade;
                // At 3.25 radii the density is below 1/32000 of the peak.
                for (unsigned a=0; a<3; ++a) {
                    float r = a==1 ? height : radius;
                    k[a] = 1.f/(r*r);
                    float minEdge = c[a]-3.25f*r, maxEdge = c[a]+3.25f*r;
                    lo[a] = next==(unsigned)lo[3] ? minEdge : fminf(minEdge,lo[a]);
                    hi[a] = next==(unsigned)lo[3] ? maxEdge : fmaxf(maxEdge,hi[a]);
                }
                ++next;
            }
        }
        hi[3] = (float)next;
    }
}
