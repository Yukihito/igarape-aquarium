#pragma once
#import "encoding.h"

typedef struct {
    id<MTLTexture> noise,dome[3];
    id<MTLComputePipelineState> makeNoise,makeDome;
} ShoreDaylight;

enum { NoiseSize=128 };

static BOOL makeDaylight(ShoreDaylight *d,id<MTLDevice> device) {
    MTLTextureDescriptor *noise=[MTLTextureDescriptor new];
    noise.textureType=MTLTextureType3D;
    noise.width=noise.height=noise.depth=NoiseSize;
    noise.pixelFormat=MTLPixelFormatRG8Unorm;
    noise.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    noise.storageMode=MTLStorageModePrivate;
    d->noise=[device newTextureWithDescriptor:noise];
    if(!d->noise)return NO;
    MTLTextureDescriptor *map=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:DomeSize height:DomeSize mipmapped:NO];
    map.storageMode=MTLStorageModePrivate;
    map.usage=noise.usage;
    for(int i=0;i<3;i++){
        d->dome[i]=[device newTextureWithDescriptor:map];
        if(!d->dome[i])return NO;
    }
    return YES;
}

static BOOL updateSky(ShoreEncoding ctx,const ShoreDaylight *d,AquaFrame *frame,ShoreHistory *next) {
    SkyUpdate sky=planSky(next,frame);
    int epoch=next->skyEpoch;
    if(!sky.reset)ctx.flow->imported|=ImgSky;
    if(sky.start==sky.end)return YES;
    noteStep(ctx.flow,sky.reset?StepSky:StepSkyRows);
    id<MTLComputeCommandEncoder> e=FRAME_STAGE(*ctx.status,frameAccess[StepSky].label,[ctx.cmd computeCommandEncoder]);
    if(!e)return NO;
    if(sky.fresh){
        [e setComputePipelineState:d->makeNoise];
        [e setTexture:d->noise atIndex:0];
        [e dispatchThreadgroups:MTLSizeMake(NoiseSize/8,NoiseSize/4,NoiseSize/4) threadsPerThreadgroup:MTLSizeMake(8,4,4)];
    }
    [e setComputePipelineState:d->makeDome];
    [e setTexture:d->noise atIndex:0];
    for(int i=sky.reset?0:2;i<=2;i++){
        uint32_t start=i==2?sky.start:0, end=i==2?sky.end:DomeSize;
        float sun[4]={frame->light[0],frame->light[1],frame->light[2],(epoch+i)*SkyInterval};
        [e setTexture:d->dome[(epoch+i)%3] atIndex:1];
        [e setBytes:sun length:sizeof(sun) atIndex:0];
        [e setBytes:&start length:sizeof(start) atIndex:1];
        [e dispatchThreadgroups:MTLSizeMake(DomeSize/8,(end-start)/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    }
    [e endEncoding];
    return YES;
}

static void bindSky(const ShoreDaylight *d,id<MTLRenderCommandEncoder> e,int epoch) {
    [e setFragmentTexture:d->dome[epoch%3] atIndex:2];
    [e setFragmentTexture:d->dome[(epoch+1)%3] atIndex:3];
}
