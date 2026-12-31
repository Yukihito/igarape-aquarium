#pragma once
#import "encoding.h"

typedef struct {
    id<MTLTexture> color,samples,depth;
} ShoreMirror;

// Only the resolved reflection survives this pass. Keep its multisample
// attachments in tile memory on Apple GPUs.
static id<MTLTexture> mirrorTarget(const ShoreMirror *m,id<MTLDevice> device,NSUInteger aa,MTLPixelFormat format) {
    MTLTextureDescriptor *t=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format
                                       width:m->color.width height:m->color.height mipmapped:NO];
    t.textureType=MTLTextureType2DMultisample;
    t.sampleCount=aa;
    t.usage=MTLTextureUsageRenderTarget;
    t.storageMode=[device supportsFamily:MTLGPUFamilyApple1]?MTLStorageModeMemoryless:MTLStorageModePrivate;
    return [device newTextureWithDescriptor:t];
}

static BOOL makeMirror(ShoreMirror *m,id<MTLDevice> device,NSUInteger aa,NSUInteger w,NSUInteger h,FrameStatus *status) {
    MTLTextureDescriptor *mirror=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:hdr
                                    width:(w+1)/2 height:(h+1)/2 mipmapped:YES];
    // Ripple minification only needs the first few levels.
    mirror.mipmapLevelCount=MIN(mirror.mipmapLevelCount,4);
    mirror.storageMode=MTLStorageModePrivate;
    mirror.usage=MTLTextureUsageRenderTarget|MTLTextureUsageShaderRead;
    m->color=FRAME_STAGE(*status,"mirror",[device newTextureWithDescriptor:mirror]);
    if(!m->color)return NO;
    m->samples=FRAME_STAGE(*status,"mirrorSamples",mirrorTarget(m,device,aa,hdr));
    if(!m->samples)return NO;
    m->depth=FRAME_STAGE(*status,"mirrorZ",mirrorTarget(m,device,aa,depth));
    if(!m->depth)return NO;
    return YES;
}

static BOOL finishMirror(ShoreEncoding ctx,const ShoreMirror *m) {
    ctx.flow->mirrorMips=m->color.mipmapLevelCount>1;
    if(ctx.flow->mirrorMips){
        noteStep(ctx.flow,StepMirrorMips);
        id<MTLBlitCommandEncoder> mip=FRAME_STAGE(*ctx.status,frameAccess[StepMirrorMips].label,[ctx.cmd blitCommandEncoder]);
        if(!mip)return NO;
        [mip generateMipmapsForTexture:m->color];
        [mip endEncoding];
    }
    return YES;
}
