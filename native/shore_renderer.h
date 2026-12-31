#pragma once
#import <MetalKit/MetalKit.h>
#import "scene.h"

// The caller owns the Rust state for the lifetime of the renderer.
@interface ShoreRenderer : NSObject
@property(nonatomic,assign) void *state;
@property(nonatomic,readonly) id<MTLDevice> device;
@property(nonatomic,readonly) MTLPixelFormat colorFormat;
@property(nonatomic) BOOL bankOff, probeOff, microOff;
- (BOOL)prepareBankToggle;
- (BOOL)hasProbes;
- (BOOL)hasMicro;
- (BOOL)prepare:(NSString *)source vertices:(const AquaVertex *)v count:(size_t)n
       indices:(const uint32_t *)indices ranges:(const AquaShoreRanges *)ranges
        images:(const AquaShoreImages *)images
     waterline:(const uint8_t *)line width:(size_t)width height:(size_t)height
        bounce:(const uint8_t *)bounce length:(size_t)bounceBytes;
- (BOOL)save:(NSString *)path;
- (BOOL)record:(void *)recorder directory:(NSString *)dir;
- (void)present:(id<CAMetalDrawable>)drawable delta:(float)dt;
@end
