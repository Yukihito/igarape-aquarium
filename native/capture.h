// Offline replay for Asase and Specimen. These callbacks run synchronously.
// The Rust recorder and simulation are separate allocations owned by the caller.
// The path returned by capture_input is valid until capture_sample.
#pragma once
#import <MetalKit/MetalKit.h>
#import "scene.h"
typedef id<MTLCommandBuffer> (^CaptureDraw)(float dt,AquaFrame *frame,bool *cached);
#import "frame.h"
#import "check_lifetimes.h"

// Deliberately replace attachments before waiting for the previous draw.
// The queue must retain GPU references even after the local pool drains.
static BOOL checkMetalLifetimes(id<MTLCommandBuffer> (^draw)(SizeTrial,unsigned,unsigned)) {
    id<MTLCommandBuffer> previous=nil;
    unsigned frame=0;
    for(unsigned t=0;t<sizeof(sizeTrials)/sizeof(*sizeTrials);t++){
        SizeTrial trial=sizeTrials[t];
        for(unsigned i=0;i<trial.count;i++,frame++) @autoreleasepool {
            id<MTLCommandBuffer> cmd=draw(trial,i,frame);
            if(!cmd || !cmd.retainedReferences){
                fprintf(stderr,"Lifetime check failed at frame %u\n",frame);
                return NO;
            }
            [cmd commit];
            [previous waitUntilCompleted];
            if(previous && previous.status!=MTLCommandBufferStatusCompleted){
                NSLog(@"%@",previous.error);
                return NO;
            }
            previous=cmd;
        }
    }
    [previous waitUntilCompleted];
    if(previous.status!=MTLCommandBufferStatusCompleted){NSLog(@"%@",previous.error);return NO;}
    printf("lifetimes,Metal,%u,OK\n",frame);
    return YES;
}

extern bool capture_pass_trace(const void *recorder);
extern const char *capture_input(void *recorder,void *state,uint32_t tick,float aspect);
extern bool capture_sample(void *recorder,void *state,uint32_t tick,const AquaFrame *frame,
                           double cpuMS,double gpuMS,int32_t thermal,bool cached);

static BOOL saveCapture(id<MTLTexture> target,NSString *path) {
    NSUInteger w=target.width,h=target.height;
    NSBitmapImageRep *rep=[[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:w pixelsHigh:h
        bitsPerSample:8 samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSCalibratedRGBColorSpace
        bitmapFormat:0 bytesPerRow:w*4 bitsPerPixel:32];
    uint8_t *data=rep.bitmapData;
    if(!data)return NO;
    [target getBytes:data bytesPerRow:w*4 fromRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0];
    for(NSUInteger i=0;i<w*h;i++){
        uint8_t *p=data+i*4;uint8_t b=p[0];p[0]=p[2];p[2]=b;
    }
    return [[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:path atomically:YES];
}

static BOOL captureFrames(void *recorder,void *state,NSString *dir,id<MTLTexture> target,
                          NSUInteger samples,NSUInteger mirrorSamples,CaptureDraw draw) {
    if(!target){NSLog(@"観察用の描画先を確保できません");return NO;}
    NSProcessInfo *host=NSProcessInfo.processInfo;
    NSString *metadata=[NSString stringWithFormat:@"%lux%lu / MSAA %lu / mirror %lu / %@ / %@",
        target.width,target.height,samples,mirrorSamples,target.device.name,host.operatingSystemVersionString];
    if(![metadata writeToFile:[dir stringByAppendingPathComponent:@"device.txt"]
            atomically:YES encoding:NSUTF8StringEncoding error:NULL])return NO;
    float aspect=(float)target.width/target.height;
    for(uint32_t i=0;;i++)@autoreleasepool{
        const char *path=capture_input(recorder,state,i,aspect);
        if(!path)return YES;
        AquaFrame frame;
        bool cached=false;
        double start=CACurrentMediaTime();
        float dt=i?1.f/60.f:0.f;
#ifdef AQUA_TEST_RECOVERY
        id<MTLCommandBuffer> cmd=exerciseFailure(i,draw,dt,&frame,&cached);
#else
        id<MTLCommandBuffer> cmd=draw(dt,&frame,&cached);
#endif
        double cpu=(CACurrentMediaTime()-start)*1000.;
        if(!cmd)return NO;
        [cmd commit];
        [cmd waitUntilCompleted];
        if(cmd.status!=MTLCommandBufferStatusCompleted){NSLog(@"%@",cmd.error);return NO;}
        double gpu=(cmd.GPUEndTime-cmd.GPUStartTime)*1000.;
        if(*path && !saveCapture(target,@(path)))return NO;
        if(!capture_sample(recorder,state,i,&frame,cpu,gpu,(int32_t)host.thermalState,cached))return NO;
    }
}
