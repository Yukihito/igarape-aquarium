// Inspect the actual Metal descriptors. No device, window or shader compilation.
#import "shore_passes.h"
#include <assert.h>
#include <string.h>

static void check(ShorePass pass, AquaView view, DrawPass solid, DrawPass leaves,
                  const char *vertex, const char *leafFragment, DrawTarget target, DrawSamples samples) {
    assert(pass.view==view && pass.solid==solid && pass.leaves==leaves);
    assert(pass.step==(view==AquaViewShadow?StepShadow:view==AquaViewMirror?StepMirror:StepStreet));
    MetalProgram a=metalPrograms[solid], b=metalPrograms[leaves];
    assert(!strcmp(a.vertex,vertex) && !strcmp(b.fragment,leafFragment));
    assert(drawRules[solid].target==target && drawRules[leaves].target==target);
    assert(attachments[target].samples==samples);
    assert(drawRules[solid].depth==DepthWrite && drawRules[leaves].depth==DepthWrite);
    if(view==AquaViewShadow){
        assert(metalFormat(target)==MTLPixelFormatInvalid);
        assert(!a.fragment && !strcmp(b.vertex,"leafSunVertex"));
    }else{
        assert(metalFormat(target)==hdr && !strcmp(a.fragment,"surface") && !strcmp(b.vertex,vertex));
    }
}

static void descriptors(DrawPass pass) {
    MTLRenderPipelineDescriptor *p=[MTLRenderPipelineDescriptor new];
    MTLDepthStencilDescriptor *z=[MTLDepthStencilDescriptor new];
    NSUInteger samples=pass>=PassBackdrop?4:2;
    assert(configureMetalDraw(pass,p,z,samples,4));
    MTLRenderPipelineColorAttachmentDescriptor *c=p.colorAttachments[0];
    DrawRule r=drawRules[pass];
    DrawAttachment a=attachments[r.target];
    assert(c.pixelFormat==metalFormat(r.target));
    assert(p.rasterSampleCount==(a.samples==SingleSample?1:a.samples==SceneSamples?samples:4));
    assert(p.depthAttachmentPixelFormat==(a.z==NoDepth?MTLPixelFormatInvalid:depth));
    assert(z.depthWriteEnabled==(r.depth==DepthWrite));
    if(r.depth!=DepthOff){
        BOOL forward=r.target==TargetShadow || r.target==TargetSpecimen;
        assert(z.depthCompareFunction==(forward?MTLCompareFunctionLessEqual:MTLCompareFunctionGreaterEqual));
    }
    if(pass==PassWings || pass==PassSediment || pass==PassFilm){
        assert(c.blendingEnabled && !z.depthWriteEnabled);
        assert(c.sourceRGBBlendFactor==MTLBlendFactorSourceAlpha);
        assert(c.destinationRGBBlendFactor==MTLBlendFactorOneMinusSourceAlpha);
        if(pass==PassFilm){
            assert(c.writeMask==MTLColorWriteMaskAll);
            assert(c.destinationAlphaBlendFactor==MTLBlendFactorOneMinusSourceAlpha);
            assert(z.depthCompareFunction==MTLCompareFunctionLessEqual);
        }else{
            assert(c.writeMask==(MTLColorWriteMaskRed|MTLColorWriteMaskGreen|MTLColorWriteMaskBlue));
            assert(z.depthCompareFunction==MTLCompareFunctionGreaterEqual);
            assert(!keepsStreetHeight(r,true,false) && !keepsStreetHeight(r,false,true));
            DrawRule bad=r;
            bad.blend=OverRGBA;
            assert(!validDrawRule(pass,bad));
            bad=r;
            bad.depth=DepthWrite;
            assert(!validDrawRule(pass,bad));
            bad=r;
            bad.target=TargetSpecimen;
            assert(!validDrawRule(pass,bad));
        }
    }else if(pass==PassFootprints || pass==PassMembranes){
        assert(c.blendingEnabled && c.sourceRGBBlendFactor==MTLBlendFactorOne);
        assert(c.destinationRGBBlendFactor==MTLBlendFactorOne);
        assert(c.pixelFormat==(pass==PassFootprints?MTLPixelFormatR16Float:MTLPixelFormatRG16Float));
    }else{
        assert(!c.blendingEnabled && c.writeMask==MTLColorWriteMaskAll);
        if(pass==PassSky || pass==PassBackdrop)
            assert(!z.depthWriteEnabled && z.depthCompareFunction==MTLCompareFunctionAlways);
    }
}

int main(void) {
    @autoreleasepool {
        assert(sizeof(scenePasses)/sizeof(scenePasses[0])==3);
        check(scenePasses[0],AquaViewShadow,PassSun,PassLeafSun,"sunVertex","leafShadow",TargetShadow,SingleSample);
        check(scenePasses[1],AquaViewMirror,PassMirror,PassLeafMirror,"mirrorVertex","leafMirror",TargetMirror,MirrorSamples);
        check(scenePasses[2],AquaViewWorld,PassWorld,PassLeafWorld,"worldVertex","leafWorld",TargetStreet,SceneSamples);
        assert(drawClearDepth(TargetShadow)==1 && drawClearDepth(TargetSpecimen)==1);
        assert(drawClearDepth(TargetStreet)==0 && drawClearDepth(TargetMirror)==0 && drawClearDepth(TargetRoad)==0);
        for(DrawTarget target=0;target<TargetCount;target++)
            assert(attachments[target].target==target);
        assert(attachments[TargetSpecimen].samples==SceneSamples);
        assert(attachments[TargetRoad].samples==SceneSamples);
        assert(drawRules[PassBakeRoad].target==TargetRoad);
        assert(drawRules[PassLiveRoad].target==TargetStreet && drawRules[PassLitRoad].target==TargetStreet);
        assert(drawRules[PassWater].target==TargetScreen && drawRules[PassWaterLens].target==TargetLens);
        assert(drawRules[PassDevelop].target==TargetScreen && drawRules[PassShafts].target==TargetShafts);
        assert(drawRules[PassBody].target==TargetStreet && drawRules[PassAnimalShadow].target==TargetShadow);
        assert(drawRules[PassSpecimenShadow].target==TargetShadow && drawRules[PassSolid].target==TargetSpecimen);
        for(DrawPass pass=0;pass<PassCount;pass++){
            assert(validDrawRule(pass,drawRules[pass]));
            if(pass>PassFilm)continue;
            assert(metalPrograms[pass].vertex);
            assert(metalPrograms[pass].fragment || pass==PassSun || pass==PassWideSun || pass==PassSpecimenShadow);
            descriptors(pass);
        }
    }
}
