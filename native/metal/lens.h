#pragma once
#import "encoding.h"

typedef struct {
    id<MTLTexture> shafts,bloom,image;
    id<MTLBuffer> exposure,focus;
    id<MTLComputePipelineState> adapt,extractSun;
} ShoreLens;

enum { BloomSize=256 };

static BOOL makeBloom(ShoreLens *l,id<MTLDevice> device) {
    MTLTextureDescriptor *bloom=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR16Float
        width:BloomSize height:BloomSize mipmapped:YES];
    bloom.storageMode=MTLStorageModePrivate;
    bloom.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    l->bloom=[device newTextureWithDescriptor:bloom];
    return l->bloom!=nil;
}

// Metering consumes only the resolved images, never their MSAA attachments.
typedef struct {
    id<MTLTexture> color,depth,mirror;
} MeterInputs;

static BOOL meterEye(ShoreEncoding ctx,ShoreLens *l,const AquaFrame *frame,MeterInputs inputs,
                     MeterUpdate eye,float distance) {
    // Meter the unexposed scene even during A/B comparisons. The queue
    // orders updates to the same small history buffer across frames.
    id<MTLComputeCommandEncoder> meter=FRAME_STAGE(*ctx.status,frameAccess[StepMeter].label,[ctx.cmd computeCommandEncoder]);
    if(!meter)return NO;
    noteStep(ctx.flow,StepMeter);
    if(eye.fresh){
        // Replace both buffers after a GPU error. Older commands may still
        // reference the old pair, so never reset its contents from the CPU.
        const float initial[]={-1.f,1.f,0.f,1.f}, startFocus=0.f;
        l->exposure=[ctx.cmd.device newBufferWithBytes:initial length:sizeof(initial) options:MTLResourceStorageModeShared];
        l->focus=[ctx.cmd.device newBufferWithBytes:&startFocus length:sizeof(startFocus) options:MTLResourceStorageModeShared];
        if(!l->exposure || !l->focus){[meter endEncoding];return NO;}
    }
    [meter setComputePipelineState:l->adapt];
    [meter setBytes:frame length:sizeof(*frame) atIndex:0];
    [meter setBuffer:l->exposure offset:0 atIndex:1];
    // A positive distance locks to the orbit subject. Smooth autofocus
    // with real frame time so looking around still works while paused.
    const float lens[]={distance,eye.blend};
    [meter setBytes:lens length:sizeof(lens) atIndex:2];
    [meter setBuffer:l->focus offset:0 atIndex:3];
    [meter setTexture:inputs.color atIndex:0];
    [meter setTexture:inputs.mirror atIndex:1];
    [meter setTexture:inputs.depth atIndex:2];
    [meter dispatchThreadgroups:MTLSizeMake(1,1,1) threadsPerThreadgroup:MTLSizeMake(256,1,1)];
    [meter endEncoding];
    return YES;
}

static BOOL extractSun(ShoreEncoding ctx,const ShoreLens *l,const AquaFrame *frame,id<MTLTexture> color) {
    ctx.flow->sunlight=frame->focus[2]>0.f;
    if(ctx.flow->sunlight){
        noteStep(ctx.flow,StepSun);
        // The resolved HDR image includes partial visibility along wire and leaf edges.
        id<MTLComputeCommandEncoder> highlights=FRAME_STAGE(*ctx.status,frameAccess[StepSun].label,[ctx.cmd computeCommandEncoder]);
        if(!highlights)return NO;
        [highlights setComputePipelineState:l->extractSun];
        [highlights setBytes:frame length:sizeof(*frame) atIndex:0];
        [highlights setTexture:color atIndex:0];
        [highlights setTexture:l->bloom atIndex:1];
        [highlights dispatchThreadgroups:MTLSizeMake(BloomSize/8,BloomSize/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
        [highlights endEncoding];
        id<MTLBlitCommandEncoder> blur=FRAME_STAGE(*ctx.status,frameAccess[StepBloom].label,[ctx.cmd blitCommandEncoder]);
        if(!blur)return NO;
        noteStep(ctx.flow,StepBloom);
        [blur generateMipmapsForTexture:l->bloom];
        [blur endEncoding];
    }
    return YES;
}
