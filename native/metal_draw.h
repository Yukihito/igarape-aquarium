#pragma once
#import <Metal/Metal.h>
#import <QuartzCore/CABase.h>
#include "draw_passes.h"

static const MTLPixelFormat hdr = MTLPixelFormatRGBA16Float;
static const MTLPixelFormat depth = MTLPixelFormatDepth32Float;
static const MTLPixelFormat screen = MTLPixelFormatBGRA8Unorm;

typedef struct {
    const char *vertex, *fragment;
} MetalProgram;

static const MetalProgram metalPrograms[PassCount] = {
    [PassSun]            = {"sunVertex",      NULL},
    [PassLeafSun]        = {"leafSunVertex",  "leafShadow"},
    [PassWideSun]        = {"wideVertex",     NULL},
    [PassWideLeaf]       = {"wideVertex",     "leafShadow"},
    [PassMirror]         = {"mirrorVertex",   "surface"},
    [PassLeafMirror]     = {"mirrorVertex",   "leafMirror"},
    [PassSky]            = {"fullScreen",     "sky"},
    [PassWorld]          = {"worldVertex",    "surface"},
    [PassLeafWorld]      = {"worldVertex",    "leafWorld"},
    [PassBakeRoad]       = {"worldVertex",    "bakeRoad"},
    [PassLitRoad]        = {"worldVertex",    "litRoad"},
    [PassLiveRoad]       = {"worldVertex",    "liveRoad"},
    [PassWings]          = {"worldVertex",    "surface"},
    [PassSediment]       = {"siltVertex",     "siltFragment"},
    [PassMembranes]      = {"membraneVertex", "membraneDepth"},
    [PassFootprints]     = {"printVertex",    "printRelief"},
    [PassShafts]         = {"fullScreen",     "shafts"},
    [PassWater]          = {"fullScreen",     "water"},
    [PassWaterLens]      = {"fullScreen",     "water"},
    [PassDevelop]        = {"fullScreen",     "develop"},
    [PassBackdrop]       = {"fullScreen",     "specimenBackdrop"},
    [PassSpecimenShadow] = {"specimenShadow", NULL},
    [PassSolid]          = {"specimenVertex", "specimenFragment"},
    [PassFilm]           = {"specimenVertex", "specimenFragment"},
};

static inline MTLPixelFormat metalFormat(DrawTarget target) {
    switch(attachments[target].color){
        case NoColor: return MTLPixelFormatInvalid;
        case HalfRGBA: return hdr;
        case HalfRG: return MTLPixelFormatRG16Float;
        case HalfRed: return MTLPixelFormatR16Float;
        case ScreenBGRA: return screen;
    }
}

static inline BOOL configureMetalDraw(DrawPass pass, MTLRenderPipelineDescriptor *p,
                                      MTLDepthStencilDescriptor *z, NSUInteger samples, NSUInteger mirror) {
    DrawRule rule=drawRules[pass];
    if(!validDrawRule(pass,rule))return NO;
    DrawAttachment a=attachments[rule.target];
    p.rasterSampleCount=a.samples==SceneSamples?samples:a.samples==MirrorSamples?mirror:1;
    if(a.z!=NoDepth){
        p.depthAttachmentPixelFormat=depth;
        z.depthWriteEnabled=rule.depth==DepthWrite;
        z.depthCompareFunction=rule.depth==DepthOff?MTLCompareFunctionAlways:
            a.z==ReversedZ?MTLCompareFunctionGreaterEqual:MTLCompareFunctionLessEqual;
    }
    MTLRenderPipelineColorAttachmentDescriptor *c=p.colorAttachments[0];
    c.pixelFormat=metalFormat(rule.target);
    c.blendingEnabled=rule.blend!=ReplaceColor;
    if(rule.blend==AddColor){
        c.sourceRGBBlendFactor=MTLBlendFactorOne;
        c.destinationRGBBlendFactor=MTLBlendFactorOne;
    }else if(rule.blend==OverRGB || rule.blend==OverRGBA){
        c.sourceRGBBlendFactor=MTLBlendFactorSourceAlpha;
        c.destinationRGBBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
        if(rule.blend==OverRGB)
            c.writeMask=MTLColorWriteMaskRed|MTLColorWriteMaskGreen|MTLColorWriteMaskBlue;
        else{
            c.sourceAlphaBlendFactor=MTLBlendFactorOne;
            c.destinationAlphaBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
        }
    }
    return keepsStreetHeight(rule,(c.writeMask & MTLColorWriteMaskAlpha)!=0,z.depthWriteEnabled);
}

// Metal binds the depth state separately. Cache by depth convention and
// access, including an explicit always/no-write state for the sky.
typedef struct {
    id<MTLRenderPipelineState> pipes[PassCount];
    id<MTLDepthStencilState> states[ReversedZ+1][DepthRead+1];
} MetalDraws;

static inline BOOL makeMetalDraw(MetalDraws *draws, id<MTLLibrary> lib, DrawPass pass,
                                 NSUInteger samples, NSUInteger mirror, BOOL audit) {
    MetalProgram spec=metalPrograms[pass];
    MTLRenderPipelineDescriptor *p=[MTLRenderPipelineDescriptor new];
    MTLDepthStencilDescriptor *z=[MTLDepthStencilDescriptor new];
    if(!spec.vertex || !configureMetalDraw(pass,p,z,samples,mirror)){
        NSLog(@"Invalid draw pass %d",pass);
        return NO;
    }
    DrawRule rule=drawRules[pass];
    DrawZ mode=attachments[rule.target].z;
    if(mode!=NoDepth && !draws->states[mode][rule.depth]){
        draws->states[mode][rule.depth]=[lib.device newDepthStencilStateWithDescriptor:z];
        if(!draws->states[mode][rule.depth])return NO;
    }
    p.vertexFunction=[lib newFunctionWithName:@(spec.vertex)];
    if(spec.fragment)p.fragmentFunction=[lib newFunctionWithName:@(spec.fragment)];
    if(!p.vertexFunction || (spec.fragment && !p.fragmentFunction)){
        NSLog(@"Missing Metal function %s",p.vertexFunction?spec.fragment:spec.vertex);
        return NO;
    }
    NSError *error=nil;
    double start=audit?CACurrentMediaTime():0;
    draws->pipes[pass]=[lib.device newRenderPipelineStateWithDescriptor:p error:&error];
    if(audit)printf("render,%s,%s,%.4f\n",spec.vertex,spec.fragment?:"depth",(CACurrentMediaTime()-start)*1000.);
    if(!draws->pipes[pass])NSLog(@"%s / %s: %@",spec.vertex,spec.fragment?:"depth",error);
    return draws->pipes[pass]!=nil;
}

static inline void bindMetalDraw(const MetalDraws *draws, id<MTLRenderCommandEncoder> encoder, DrawPass pass) {
    DrawRule rule=drawRules[pass];
    DrawZ mode=attachments[rule.target].z;
    [encoder setRenderPipelineState:draws->pipes[pass]];
    if(mode!=NoDepth)[encoder setDepthStencilState:draws->states[mode][rule.depth]];
}
