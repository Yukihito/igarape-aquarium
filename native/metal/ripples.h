#pragma once
#import "encoding.h"

typedef struct {
    id<MTLBuffer> packets;
    id<MTLTexture> coast,plants,slope,beams;
    id<MTLComputePipelineState> prepare,breeze,waves;
} ShoreWind;

enum { WaveSize=1024 };

static BOOL makeWind(ShoreWind *w,id<MTLDevice> device,const uint8_t *line,size_t width,size_t height) {
    MTLTextureDescriptor *bank=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRG8Unorm
                                                          width:width height:height mipmapped:NO];
    bank.usage=MTLTextureUsageShaderRead;
    bank.storageMode=MTLStorageModeShared;
    w->coast=[device newTextureWithDescriptor:bank];
    if(!w->coast)return NO;
    [w->coast replaceRegion:MTLRegionMake2D(0,0,width,height) mipmapLevel:0 withBytes:line bytesPerRow:2*width];
    w->packets=[device newBufferWithLength:sizeof(AquaWindPacket)*AquaGustSlots*AquaPacketsPerGust
                                      options:MTLResourceStorageModePrivate];
    if(!w->packets)return NO;
    MTLTextureDescriptor *field=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:hdr width:WaveSize height:WaveSize mipmapped:NO];
    field.storageMode=MTLStorageModePrivate;
    field.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    w->slope=[device newTextureWithDescriptor:field];
    w->beams=[device newTextureWithDescriptor:field];
    if(!w->slope || !w->beams)return NO;
    field.width=128;
    field.height=192;
    w->plants=[device newTextureWithDescriptor:field];
    if(!w->plants)return NO;
    return YES;
}

static BOOL updateWind(ShoreEncoding ctx,const ShoreWind *w,const AquaShoreDraw *draw) {
    const AquaFrame *frame=&draw->model.frame;
    // The canopy still moves when the water is entirely out of view.
    id<MTLComputeCommandEncoder> wind=FRAME_STAGE(*ctx.status,frameAccess[StepPackets].label,[ctx.cmd computeCommandEncoder]);
    if(!wind)return NO;
    [wind setBytes:frame length:sizeof(*frame) atIndex:0];
    // Even at grazing angles, water outside the cached grid needs the packets.
    [wind setBuffer:w->packets offset:0 atIndex:1];
    noteStep(ctx.flow,StepPackets);
    [wind setComputePipelineState:w->prepare];
    [wind dispatchThreadgroups:MTLSizeMake(1,1,1)
        threadsPerThreadgroup:MTLSizeMake(AquaGustSlots*AquaPacketsPerGust,1,1)];
    noteStep(ctx.flow,StepPlants);
    [wind setComputePipelineState:w->breeze];
    [wind setTexture:w->plants atIndex:0];
    [wind dispatchThreadgroups:MTLSizeMake(w->plants.width/8,w->plants.height/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    ctx.flow->waves=frame->focus[3]>0.f;
    if(ctx.flow->waves){
        noteStep(ctx.flow,StepWaves);
        [wind setComputePipelineState:w->waves];
        [wind setBytes:&draw->waves length:sizeof(draw->waves) atIndex:2];
        [wind setBytes:draw->wakes length:sizeof(draw->wakes) atIndex:3];
        [wind setTexture:w->slope atIndex:0];
        [wind setTexture:w->beams atIndex:1];
        [wind setTexture:w->coast atIndex:2];
        _Static_assert(WaveSize%AquaBeamTile==0,"Full caustic tiles");
        [wind dispatchThreadgroups:MTLSizeMake(WaveSize/AquaBeamTile,WaveSize/AquaBeamTile,1)
            threadsPerThreadgroup:MTLSizeMake(AquaBeamTile,AquaBeamTile,1)];
    }
    [wind endEncoding];
    return YES;
}
