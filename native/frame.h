#pragma once
#import <MetalKit/MetalKit.h>

// Store only literal stage names. Report a persistent failure without flooding
// the system log at the display refresh rate.
typedef struct {
    const char *stage, *lastFailure;
    NSUInteger failures;
} FrameStatus;

static void frameResult(FrameStatus *status,NSString *app,id<MTLTexture> target,BOOL ok) {
    if(ok){
        if(status->failures)NSLog(@"%@ 描画復旧 (%lu 回失敗)",app,status->failures);
        status->failures=0;
        return;
    }
    const char *stage=status->stage ?: "target";
    if(!status->lastFailure || strcmp(status->lastFailure,stage))status->failures=0;
    status->lastFailure=stage;
    NSUInteger n=++status->failures;
    if(n<=2 || n%60==0)NSLog(@"%@ 描画失敗 [%s] %lu×%lu (%lu 回連続)",app,stage,target.width,target.height,n);
}

#ifdef AQUA_TEST_RECOVERY
#import "../tests/recovery.h"
#else
#define FRAME_RESOURCE(name, ...) (__VA_ARGS__)
#endif

// Record the operation before invoking Metal. A nil result must be checked at
// the call site, before any messages are sent to the missing encoder.
#define FRAME_STAGE(status, name, ...) ((status).stage=(name), FRAME_RESOURCE(name, __VA_ARGS__))
