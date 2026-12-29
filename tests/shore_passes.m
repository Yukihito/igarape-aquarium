// Check the actual table used by the encoder, without a drawable or GPU.
#import "shore_passes.h"
#include <assert.h>
#include <string.h>

static void check(ShorePass pass, AquaView view, ShoreStage solid, ShoreStage leaves,
                  const char *vertex, const char *leafFragment, ShoreSamples samples) {
    assert(pass.view==view && pass.solid==solid && pass.leaves==leaves);
    ShorePipeline a=pipelines[pass.solid], b=pipelines[pass.leaves];
    assert(!strcmp(a.vertex,vertex) && !strcmp(b.fragment,leafFragment));
    assert(a.samples==samples && b.samples==samples);
    assert(a.depth==b.depth && a.color==b.color && a.blend==b.blend);
    if(view==AquaViewShadow){
        assert(a.depth==ShadowWrite && a.color==MTLPixelFormatInvalid);
        assert(!a.fragment && !strcmp(b.vertex,"leafSunVertex"));
    }else{
        assert(a.depth==SceneWrite && a.color==hdr);
        assert(!strcmp(a.fragment,"surface") && !strcmp(b.vertex,vertex));
    }
}

int main(void) {
    assert(sizeof(scenePasses)/sizeof(scenePasses[0])==3);
    check(scenePasses[0],AquaViewShadow,Sun,LeafSun,"sunVertex","leafShadow",SingleSample);
    check(scenePasses[1],AquaViewMirror,Mirror,LeafMirror,"mirrorVertex","leafMirror",MirrorSamples);
    check(scenePasses[2],AquaViewWorld,World,LeafWorld,"worldVertex","leafWorld",SceneSamples);
    for(int i=0;i<Stages;i++){
        ShorePipeline p=pipelines[i];
        assert(p.vertex && (p.fragment || i==Sun));
        if(p.samples==SceneSamples)assert(p.color==hdr && p.depth!=NoDepth);
        if(p.blend==OverRGB)assert(p.depth==SceneRead);
    }
}
