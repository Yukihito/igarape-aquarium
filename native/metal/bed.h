#pragma once
#import "encoding.h"

typedef struct {
    id<MTLTexture> prints,membranes,probes;
} ShoreBed;

// The contact clock controls the atlas, independently of the camera.
static BOOL trackSand(ShoreEncoding ctx,const ShoreBed *bed,const MetalDraws *draws,
                      void *state,float t,ShoreHistory *next) {
    if(!updateTracks(next,t)){
        ctx.flow->imported|=ImgTracks;
        return YES;
    }
    noteStep(ctx.flow,StepTracks);
    AquaTracks tracks;
    ctx.status->stage="shore_tracks";
    if(!shore_tracks(state,&tracks,sizeof(tracks)))return NO;
    memcpy(next->patches,tracks.patches,sizeof(tracks.patches));
    size_t count=tracks.imprintCount;
    if(count>SIZE_MAX/sizeof(AquaImprint) || (count && !tracks.imprints))return NO;
    // newBufferWithBytes copies the slice before the next Rust callback.
    id<MTLBuffer> instances=nil;
    if(count){
        instances=FRAME_STAGE(*ctx.status,"imprints",[ctx.cmd.device newBufferWithBytes:tracks.imprints length:sizeof(AquaImprint)*count options:MTLResourceStorageModeShared]);
        if(!instances)return NO;
    }
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=bed->prints;
    pass.colorAttachments[0].loadAction=MTLLoadActionClear;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> e=FRAME_STAGE(*ctx.status,frameAccess[StepTracks].label,[ctx.cmd renderCommandEncoderWithDescriptor:pass]);
    if(!e)return NO;
    if(count){
        float now=(float)next->printTick/AquaContactHz;
        bindMetalDraw(draws,e,PassFootprints);
        [e setVertexBuffer:instances offset:0 atIndex:0];
        [e setVertexBytes:&now length:sizeof(now) atIndex:1];
        [e drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4 instanceCount:count];
    }
    [e endEncoding];
    return YES;
}
