#include "suspension.h"
#include <assert.h>

int main(void) {
    AquaShoreDraw draw = {0};
    AquaSiltCloud cloud = {0};
    AquaFloat4 shape[AquaSiltLobes] = {0};
    packSuspension(&draw, &cloud, shape);
    assert(cloud.upper[AquaSwimWakes-1][3] == 0.f);

    // Two kicks at one location, one bank each. Include a zero-load
    // neighbour, a just-emitted kick and an expired kick.
    AquaPlume kick = {{1.f,2.f,1.f,.5f}, {1.f,0.f,0.f,0.f},
                      {-.21f,-.2f,-.19f,-.18f}, {1.f,0.f,0.f,0.f}};
    draw.plumeCount = 4;
    for (int i=0; i<4; ++i) draw.plumes[i] = kick;
    draw.plumes[0].axis[2] = 2*65536+37;
    draw.plumes[0].axis[0] = 0.f;
    draw.plumes[0].axis[1] = 1.f;
    draw.plumes[1].origin[3] = 3.f;
    draw.plumes[2].origin[3] = 0.f;
    packSuspension(&draw, &cloud, shape);
    assert(cloud.lower[0][3]==0 && cloud.upper[0][3]==1);
    assert(cloud.lower[1][3]==1 && cloud.upper[1][3]==1);
    assert(cloud.lower[2][3]==1 && cloud.upper[2][3]==2);
    assert(cloud.centers[0][2]<2.f && cloud.centers[0][1]>-.21f);
    assert(fabsf(cloud.centers[0][2]+cloud.centers[1][0]-3.f)<1.e-6f);
    assert(fabsf(cloud.centers[0][0]-cloud.centers[1][2]+1.f)<1.e-6f);
    assert(shape[0][1]>shape[0][0] && shape[0][0]==shape[0][2]);

    draw.plumeCount = AquaSiltCapacity;
    for (int i=0; i<AquaSiltCapacity; ++i) {
        draw.plumes[i] = kick;
        draw.plumes[i].axis[2] = (float)((i%AquaSwimWakes)*65536+i);
        for (int j=0; j<4; ++j) draw.plumes[i].load[j] = .5f;
    }
    packSuspension(&draw, &cloud, shape);
    assert(cloud.upper[AquaSwimWakes-1][3]==AquaSiltLobes);
    for (int g=0; g<AquaSwimWakes; ++g)
        for (int i=(int)cloud.lower[g][3]; i<(int)cloud.upper[g][3]; ++i)
            for (int a=0; a<3; ++a) {
                float r = 3.f/sqrtf(shape[i][a]);
                assert(cloud.lower[g][a] < cloud.centers[i][a]-r);
                assert(cloud.upper[g][a] > cloud.centers[i][a]+r);
            }
    // No stale work after the clock jumps past the plume lifetime.
    draw.plumeCount = 0;
    packSuspension(&draw, &cloud, shape);
    assert(cloud.upper[AquaSwimWakes-1][3]==0);
}
