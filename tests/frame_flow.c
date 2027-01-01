// No device or generated shaders. Exercise the shared dependency check with
// both legal orders and deliberately broken copies of complete frames.
#include "frame_flow.h"
#include <string.h>

static FrameFlow street(bool metal, int road, int sky, unsigned options) {
    FrameFlow f = {.waves=options&1, .mirrorMips=options&2, .sunlight=options&4,
                   .adaptation=options&8, .lens=options&16};
    f.validCache=WorldCache|ViewCache;
    if (sky) f.imported |= ImgSky;
    if (sky!=2) noteStep(&f,sky ? StepSkyRows : StepSky);
    if (options&32) f.imported |= ImgTracks;
    else noteStep(&f,StepTracks);
    noteStep(&f,StepPackets);
    noteStep(&f,StepPlants);
    if (f.waves) noteStep(&f,StepWaves);
    if (road==2) f.imported |= ImgRoad;
    if (metal && road==1) noteStep(&f,StepBake);
    noteStep(&f,StepMembranes);
    noteStep(&f,StepShadow);
    noteStep(&f,StepMirror);
    if (!metal && f.mirrorMips) noteStep(&f,StepMirrorMips);
    if (!metal && road==1) noteStep(&f,StepBake);
    noteStep(&f,StepStreet);
    noteStep(&f,road ? StepCached : StepLive);
    noteStep(&f,StepDetail);
    noteStep(&f,StepResolve);
    if (metal && f.mirrorMips) noteStep(&f,StepMirrorMips);
    noteStep(&f,StepAir);
    noteStep(&f,StepMeter);
    if (f.sunlight) {
        noteStep(&f,StepSun);
        noteStep(&f,StepBloom);
    }
    noteStep(&f,f.lens ? StepWaterLens : StepWater);
    if (f.lens) noteStep(&f,StepDevelop);
    return f;
}

static FrameFlow omit(FrameFlow f, FrameStep step) {
    for (unsigned i=0; i<f.count; ++i) {
        if (f.order[i]!=step) continue;
        --f.count;
        memmove(&f.order[i],&f.order[i+1],(f.count-i)*sizeof(FrameStep));
        return f;
    }
    assert(false);
    return f;
}

static void expect(FrameFlow f, FlowIssue issue, FrameStep step, uint32_t image) {
    FlowCheck c=checkFlow(&f);
    assert(c.issue==issue && c.step==step && c.images==image);
}

int main(void) {
    for (int backend=0; backend<2; ++backend)
        for (int road=0; road<3; ++road)
            for (int sky=0; sky<3; ++sky)
                for (unsigned options=0; options<64; ++options) {
                    FrameFlow f=street(backend,road,sky,options);
                    assert(checkFlow(&f).issue==FlowOK);
                    if (!backend) for (unsigned i=1; i<f.count; ++i)
                        assert(frameAccess[f.order[i-1]].group<=frameAccess[f.order[i]].group);
                }

    FrameFlow f=street(false,1,0,31);
    assert(stepAccess(&f,StepWater).reads & ImgMembranes);
    assert(stepAccess(&f,StepWaterLens).reads & ImgMembranes);
    expect(omit(f,StepBake),MissingInput,StepCached,ImgRoad);
    expect(omit(f,StepTracks),MissingInput,StepCached,ImgTracks);
    expect(omit(f,StepShadow),MissingInput,StepMirror,ImgShadow);
    expect(omit(f,StepResolve),MissingInput,StepAir,SceneDepth);
    expect(omit(f,StepMirrorMips),MissingInput,StepWaterLens,MirrorChain);
    expect(omit(f,StepWaterLens),MissingInput,StepDevelop,LensImage);
    expect(omit(f,StepDevelop),MissingResult,StepCount,StreetResult);
    expect(omit(f,StepMeter),MissingInput,StepWaterLens,MeterHistory);
    expect(omit(f,StepSun),MissingInput,StepBloom,SunImage);
    noteStep(&f,StepTracks);
    expect(f,DuplicateOutput,StepTracks,ImgTracks);

    // Reordering the shadow behind its first reader is invalid even though
    // both products would exist by the end of the frame.
    f=street(true,2,2,0);
    f=omit(f,StepShadow);
    noteStep(&f,StepShadow);
    expect(f,MissingInput,StepMirror,ImgShadow);
    f=street(false,0,2,0);
    expect(omit(f,StepMeter),MissingResult,StepCount,MeterHistory);
    noteStep(&f,StepWaves);
    expect(f,UnusedOutput,StepWaves,WaveField);
    f=street(false,0,0,4);
    f.sunlight=false;
    expect(f,UnusedOutput,StepBloom,SunChain);
    f=street(false,1,0,0);
    f.imported|=ImgRoad;
    expect(f,DuplicateOutput,StepBake,ImgRoad);
    f=street(true,2,1,0);
    f.imported&=~ImgRoad;
    expect(f,MissingInput,StepCached,ImgRoad);

    f=street(false,2,2,32);
    f.validCache=WorldCache; // A resize preserves world-space images only.
    expect(f,ExpiredImage,StepCount,ImgRoad);
    f.validCache=0;
    expect(f,ExpiredImage,StepCount,WorldCache|ImgRoad);
    f.validCache=AllProducts;
    for (unsigned bit=1;bit<=FutureSky;bit<<=1) {
        if (bit & (WorldCache|ViewCache)) continue;
        f.imported=WorldCache|ImgRoad|bit;
        expect(f,ExpiredImage,StepCount,bit);
    }

    FrameFlow exhibit={.specimen=true};
    noteStep(&exhibit,StepExhibitShadow);
    noteStep(&exhibit,StepExhibit);
    noteStep(&exhibit,StepExhibitResolve);
    assert(checkFlow(&exhibit).issue==FlowOK);
    expect(omit(exhibit,StepExhibitShadow),MissingInput,StepExhibit,ImgShadow);
    expect(omit(exhibit,StepExhibitResolve),MissingResult,StepCount,ExhibitResult);
    exhibit.validCache=WorldCache;
    exhibit.imported=ImgSky;
    expect(exhibit,ExpiredImage,StepCount,ImgSky);
    for (unsigned i=0;i<=StepCount;++i) noteStep(&exhibit,StepExhibit);
    exhibit.imported=0;
    assert(checkFlow(&exhibit).issue==BadStep);
}
