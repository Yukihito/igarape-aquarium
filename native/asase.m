#import <AppKit/AppKit.h>
#import <GameController/GameController.h>
#import <MetalKit/MetalKit.h>
#import "capture.h"
#import "shore_passes.h"
#import "shore_actions.h"

enum { Concrete, Asphalt, Silt, Humus, Bark, ReliefCount };

@interface Shore : NSObject <MTKViewDelegate, NSApplicationDelegate>
@property(nonatomic,assign) void *state;
@property(nonatomic,strong) id<MTLDevice> device;
@property(nonatomic,strong) NSWindow *window;
- (BOOL)prepare:(NSString *)source vertices:(const AquaVertex *)v count:(size_t)n
       indices:(const uint32_t *)indices ranges:(const AquaShoreRanges *)ranges
        images:(const AquaShoreImages *)images
     waterline:(const uint8_t *)line width:(size_t)width height:(size_t)height
        bounce:(const uint8_t *)bounce length:(size_t)bounceBytes;
- (BOOL)save:(NSString *)path;
@end

@interface PathView : MTKView
@property(nonatomic,weak) Shore *shore;
- (void)stopWalking:(NSNotification *)note;
- (void)syncMode:(BOOL)walking;
- (void)readController;
@end

@implementation PathView {
    uint32_t _keys;
    BOOL _dragged, _walking, _captured, _resumePointer;
    GCExtendedGamepad *_pad;
    uint32_t _held;
}
- (BOOL)acceptsFirstResponder {return YES;}
- (void)hint {
    if(shore_can_resume(self.shore.state)){
        self.window.subtitle=_pad?@"Y / B  元の場所に戻る　LB / RB  個体　RT / LT  ズーム":
            @"F / Esc  元の場所に戻る　ドラッグ  回転　スクロール  ズーム";
        return;
    }
    if(_pad && !_captured){
        self.window.subtitle=_walking?
            @"十字キー ←  アノマロカリス　→  三葉虫　A  しゃがむ／立つ　X  波紋　B  鑑賞に戻る":
            @"Y / F  歩く　十字キー  視点　LB / RB  個体　RT / LT  ズーム";
        return;
    }
    self.window.subtitle=!_walking?@"F  歩く":_captured?
        @"WASD  移動　C  しゃがむ／立つ　1  アノマロカリス　2  三葉虫　Esc  鑑賞に戻る":
        @"クリックで見回す　1  アノマロカリス　2  三葉虫　Esc  鑑賞に戻る";
}
- (void)releasePointer {
    if(!_captured)return;
    _captured=NO;
    CGAssociateMouseAndMouseCursorPosition(true);
    self.window.acceptsMouseMovedEvents=NO;
    [NSCursor unhide];
}
- (void)capturePointer {
    if(!_walking || _captured || !self.window.isKeyWindow || !NSApp.isActive)return;
    // Keep the physical pointer over this view. Use relative motion so
    // repeated turns do not hit the edges of the display or the menu bar.
    NSPoint middle=NSMakePoint(NSMidX(self.bounds),NSMidY(self.bounds));
    NSPoint p=[self.window convertPointToScreen:[self convertPoint:middle toView:nil]];
    if(CGWarpMouseCursorPosition(CGPointMake(p.x,NSMaxY(NSScreen.screens.firstObject.frame)-p.y))!=kCGErrorSuccess ||
       CGAssociateMouseAndMouseCursorPosition(false)!=kCGErrorSuccess)return;
    _captured=YES;
    [NSCursor hide];
    self.window.acceptsMouseMovedEvents=YES;
    [self hint];
}
- (void)syncMode:(BOOL)walking {
    _walking=walking;
    _keys=0;
    shore_event(self.shore.state,ShoreClearControls,0,0);
    if(!_walking)[self releasePointer];
    [self hint];
}
- (void)stopWalking:(NSNotification *)note {
    _held=UINT32_MAX; // Ignore buttons held across a focus change.
    _resumePointer=NO;
    [self releasePointer];
    [self syncMode:_walking];
}
- (void)mouseMoved:(NSEvent *)e {
    if(_captured)shore_event(self.shore.state,ShoreLook,e.deltaX,e.deltaY);
}
- (void)mouseDown:(NSEvent *)e {
    _dragged=NO;
    [self.window makeFirstResponder:self];
    if(_walking && !_captured){
        [self capturePointer];
        _dragged=_captured;
    }
}
- (void)mouseUp:(NSEvent *)e {
    if(_dragged || self.bounds.size.height<=0)return;
    if(_captured){shore_event(self.shore.state,ShoreTap,0,0);return;}
    NSPoint p=[self convertPoint:e.locationInWindow fromView:nil];
    NSSize s=self.bounds.size;
    shore_event(self.shore.state,ShoreTap,(2*p.x-s.width)/s.height,(2*p.y-s.height)/s.height);
}
- (void)rightMouseDragged:(NSEvent *)e {
    if(_walking){shore_event(self.shore.state,ShoreLook,e.deltaX,e.deltaY);return;}
    float scale=0.69/MAX(self.bounds.size.height,1.);
    shore_event(self.shore.state,ShorePan,e.deltaX*scale,e.deltaY*scale);
}
- (void)mouseDragged:(NSEvent *)e {
    _dragged=YES;
    if(e.modifierFlags & NSEventModifierFlagShift)[self rightMouseDragged:e];
    else shore_event(self.shore.state,ShoreLook,e.deltaX,e.deltaY);
}
- (void)scrollWheel:(NSEvent *)e {
    shore_event(self.shore.state,ShoreZoom,-e.scrollingDeltaY*(e.hasPreciseScrollingDeltas?0.005:0.09),0);
}
- (void)magnifyWithEvent:(NSEvent *)e {shore_event(self.shore.state,ShoreZoom,-e.magnification,0);}
- (void)command:(ShoreAction)action {
    BOOL wasInspecting=shore_can_resume(self.shore.state);
    BOOL walking=shore_event(self.shore.state,action,0,0);
    BOOL inspecting=shore_can_resume(self.shore.state);
    if(walking!=_walking || action==ShoreReset || inspecting!=wasInspecting){
        if(inspecting)_resumePointer=_captured;
        [self syncMode:walking];
        if(walking && wasInspecting && action==ShoreWalk && _resumePointer)[self capturePointer];
    }else if(walking && (action==ShoreSwimmer || action==ShoreCrawler)){
        self.window.subtitle=action==ShoreSwimmer?@"アノマロカリスを画面中央に合わせてください":@"三葉虫を画面中央に合わせてください";
        [NSObject cancelPreviousPerformRequestsWithTarget:self selector:@selector(hint) object:nil];
        [self performSelector:@selector(hint) withObject:nil afterDelay:1.6];
    }
}
- (ShoreAction)backAction {return _walking || shore_can_resume(self.shore.state)?ShoreWalk:ShoreReset;}
// Poll on the drawing thread so input, view changes and the Rust state
// always share the same Cocoa run loop. A pad can be attached mid-walk.
- (void)readController {
    if(!self.window.isKeyWindow || !NSApp.isActive)return;
    GCExtendedGamepad *pad=GCController.current.extendedGamepad;
    if(!pad){
        for(GCController *device in GCController.controllers){
            pad=device.extendedGamepad;
            if(pad)break;
        }
    }
    [self samplePad:pad];
}
- (void)samplePad:(GCExtendedGamepad *)pad {
    if(pad!=_pad){
        _pad=pad;
        _held=0;
        shore_event(self.shore.state,ShoreStick,0,0);
        shore_event(self.shore.state,ShoreAim,0,0);
        shore_event(self.shore.state,ShoreTriggers,0,0);
        [self hint];
    }
    if(!pad)return;
    // Keep a stable bit per physical button even if a press changes mode.
    const struct { BOOL pressed; ShoreAction action; BOOL enabled; } bindings[]={
        {pad.buttonY.pressed,ShoreWalk,YES}, {pad.buttonB.pressed,self.backAction,YES},
        {pad.buttonA.pressed,ShoreCrouch,_walking}, {pad.buttonX.pressed,ShoreTap,YES},
        {pad.buttonMenu.pressed,ShorePause,YES},
        {pad.leftShoulder.pressed,ShorePrevious,!_walking}, {pad.rightShoulder.pressed,ShoreNext,!_walking},
        {pad.dpad.left.pressed,ShoreSwimmer,YES}, {pad.dpad.right.pressed,ShoreCrawler,YES},
        {pad.dpad.up.pressed,ShoreOverview,!_walking}, {pad.dpad.down.pressed,_walking?ShoreReset:ShoreStreet,YES}
    };
    uint32_t buttons=0;
    const ShoreAction *action=NULL;
    for(size_t i=0;i<sizeof(bindings)/sizeof(bindings[0]);i++){
        if(!bindings[i].pressed)continue;
        uint32_t bit=1u<<i;
        buttons|=bit;
        if(!(_held&bit) && !action && bindings[i].enabled)action=&bindings[i].action;
    }
    _held=buttons;
    void *state=self.shore.state;
    // Let a mode change see the stick position from this same poll.
    shore_event(state,ShoreStick,pad.leftThumbstick.xAxis.value,pad.leftThumbstick.yAxis.value);
    if(action)[self command:*action];
    shore_event(state,ShoreAim,pad.rightThumbstick.xAxis.value,pad.rightThumbstick.yAxis.value);
    shore_event(state,ShoreTriggers,pad.leftTrigger.value,pad.rightTrigger.value);
}
- (void)choose:(NSMenuItem *)item {
    NSEvent *event=NSApp.currentEvent;
    if(event.type==NSEventTypeKeyDown && event.isARepeat)return;
    [self command:(ShoreAction)item.tag];
    if(item.tag==ShoreWalk && _walking)[self capturePointer];
}
- (BOOL)validateMenuItem:(NSMenuItem *)item {
    if(item.tag==ShoreGrain || item.tag==ShoreSpill || item.tag==ShoreAdaptation ||
       item.tag==ShoreFocusDrift || item.tag==ShoreDepthOfField)
        item.state=shore_effect_enabled(self.shore.state,(uint32_t)item.tag)?NSControlStateValueOn:NSControlStateValueOff;
    if(item.tag==ShoreWalk)item.title=_walking?@"鑑賞に戻る":shore_can_resume(self.shore.state)?@"歩いていた場所に戻る":@"一人称で歩く";
    if(item.tag==ShoreSwimmer)item.title=_walking?@"目の前のアノマロカリスを追う":@"アノマロカリスを追う";
    if(item.tag==ShoreCrawler)item.title=_walking?@"目の前の三葉虫を追う":@"三葉虫を追う";
    if(item.tag==ShoreReset)item.title=_walking?@"道の入口に戻る":@"最初の水辺に戻る";
    if(item.tag==ShoreCrouch)return _walking;
    return !_walking || (item.tag!=ShorePrevious && item.tag!=ShoreNext);
}
- (BOOL)direction:(NSEvent *)e pressed:(BOOL)pressed {
    // Keep the two sets of keys independent when e.g. W and ↑ overlap.
    uint32_t bit;
    if(e.keyCode>=123 && e.keyCode<=126)bit=e.keyCode-123;
    else if(_walking) {
        switch(e.keyCode){
            case 0: bit=4;break;  // A
            case 2: bit=5;break;  // D
            case 1: bit=6;break;  // S
            case 13:bit=7;break;  // W
            default:return NO;
        }
    }else return NO;
    // Movement is continuous. A repeat from the previous mode must not
    // turn a held walking arrow into a pan that cancels tracking.
    if(pressed && e.isARepeat)return YES;
    if(pressed)_keys|=1u<<bit;
    else _keys&=~(1u<<bit);
    shore_event(self.shore.state,ShoreKeys,(_keys|(_keys>>4))&15,0);
    return YES;
}
- (void)keyDown:(NSEvent *)e {
    if(e.keyCode==53){
        if(!e.isARepeat)[self command:self.backAction];
    }else if(![self direction:e pressed:YES])[super keyDown:e];
}
- (void)keyUp:(NSEvent *)e {
    if(![self direction:e pressed:NO])[super keyUp:e];
}
@end

enum { NoiseSize=128, DomeSize=2048, BloomSize=256, WaveSize=1024 };
static const float SkyInterval=2.;

// These keys describe commands already handed to the serial Metal queue.
// A frame edits its own copy until all encoders have succeeded.
typedef struct {
    int skyEpoch, printTick;
    uint32_t rowsReady;
    AquaFloat4 patches[AquaCrawlers];
    AquaFrame roadView;
    NSUInteger stillFrames;
} ShoreCache;

static const ShoreCache emptyCache={.skyEpoch=-1,.printTick=-1};

@implementation Shore {
    id<MTLCommandQueue> _queue;
    id<MTLBuffer> _vertices,_indices,_exposure,_focus,_windPackets;
    id<MTLRenderPipelineState> _pipes[Stages];
    id<MTLDepthStencilState> _write,_read,_sunWrite;
    id<MTLTexture> _albedo[ReliefCount],_detail[ReliefCount],_zinc,_plates,_sprigs,_danchi,_cuticle,_fallen;
    id<MTLTexture> _shadow,_membranes,_mirror,_mirrorSamples,_mirrorZ,_world,_worldZ,_samples,_sceneZ,_shafts,_lensImage;
    id<MTLComputePipelineState> _makeNoise,_makeDome,_extractSun,_prepareWind,_makeWaves,_bendPlants,_adapt;
    id<MTLTexture> _slope,_curvature,_waterline,_wind,_bankLight,_black;
    BOOL _bankOff,_probeOff,_microOff;
    id<MTLTexture> _probes,_micro,_flatMicro;
    id<MTLTexture> _cloudNoise,_dome[3],_bloom;
    ShoreCache _cache;
    FrameStatus _status,_roadStatus;
    AquaShoreRanges _ranges;
    NSUInteger _aa,_mirrorAA;
    double _last;
    id<MTLTexture> _road,_cracks,_prints;
}
- (id<MTLTexture>)texture:(MTLPixelFormat)format w:(NSUInteger)w h:(NSUInteger)h samples:(NSUInteger)aa {
    MTLTextureDescriptor *t=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
    t.usage=MTLTextureUsageRenderTarget;
    if(aa>1){ t.textureType=MTLTextureType2DMultisample;t.sampleCount=aa; }
    if(aa==1 || format==hdr)t.usage|=MTLTextureUsageShaderRead;
    t.storageMode=format==screen?MTLStorageModeShared:MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:t];
}
- (id<MTLTexture>)surfaceImage:(AquaPng)png {
    NSData *data=[NSData dataWithBytesNoCopy:(void *)png.data length:png.len freeWhenDone:NO];
    NSError *error=nil;
    MTKTextureLoader *loader=[[MTKTextureLoader alloc] initWithDevice:_device];
    id<MTLTexture> src=[loader newTextureWithData:data options:@{
        MTKTextureLoaderOptionSRGB:@NO, MTKTextureLoaderOptionGenerateMipmaps:@YES
    } error:&error];
    if(!src)NSLog(@"%@",error);
    return src;
}
// Keep each signed direction in four adjacent depth slices. Unlike the
// material array below this volume needs filtering between slices.
- (BOOL)uploadProbes:(AquaRawMap)map {
    if(!map.len)return YES;
    const NSUInteger w=71,h=105,d=4*6;
    if(!map.data || map.len!=w*h*d*4)return NO;
    MTLTextureDescriptor *desc=[MTLTextureDescriptor new];
    desc.textureType=MTLTextureType3D;
    desc.pixelFormat=MTLPixelFormatRGBA8Unorm;
    desc.width=w;desc.height=h;desc.depth=d;
    desc.storageMode=MTLStorageModeShared;
    desc.usage=MTLTextureUsageShaderRead;
    _probes=[_device newTextureWithDescriptor:desc];
    if(!_probes)return NO;
    [_probes replaceRegion:MTLRegionMake3D(0,0,0,w,h,d) mipmapLevel:0 slice:0
                  withBytes:map.data bytesPerRow:w*4 bytesPerImage:w*h*4];
    return YES;
}
- (BOOL)uploadRelief:(AquaRawMap)map {
    MTLTextureDescriptor *desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
        width:1 height:1 mipmapped:NO];
    desc.textureType=MTLTextureType2DArray;
    desc.arrayLength=3;
    desc.storageMode=MTLStorageModeShared;
    desc.usage=MTLTextureUsageShaderRead;
    _flatMicro=[_device newTextureWithDescriptor:desc];
    if(!_flatMicro)return NO;
    if(!map.len)return YES;
    const NSUInteger w=512,layer=w*w*4;
    if(!map.data || map.len!=3*layer)return NO;
    desc.width=w;desc.height=w;desc.mipmapLevelCount=10;
    _micro=[_device newTextureWithDescriptor:desc];
    if(!_micro)return NO;
    for(NSUInteger i=0;i<3;i++)
        [_micro replaceRegion:MTLRegionMake2D(0,0,w,w) mipmapLevel:0 slice:i
                    withBytes:map.data+i*layer bytesPerRow:w*4 bytesPerImage:layer];
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
    if(!blit)return NO;
    [blit generateMipmapsForTexture:_micro];
    [blit endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    return cmd.status==MTLCommandBufferStatusCompleted;
}
- (void)bindRelief:(id<MTLRenderCommandEncoder>)e {
    [e setFragmentTexture:(_micro && !_microOff ? _micro : _flatMicro) atIndex:27];
}
// Bake once so filtering at grazing angles averages the micro-relief too.
- (BOOL)bakeSurface:(AquaPng)data index:(NSUInteger)i pipeline:(id<MTLComputePipelineState>)bake {
    id<MTLTexture> src=[self surfaceImage:data];
    if(!src)return NO;
    MTLTextureDescriptor *tile=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
        width:src.width height:src.height mipmapped:YES];
    tile.storageMode=MTLStorageModePrivate;
    tile.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _albedo[i]=[_device newTextureWithDescriptor:tile];
    _detail[i]=[_device newTextureWithDescriptor:tile];
    if(!_albedo[i] || !_detail[i])return NO;
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    id<MTLComputeCommandEncoder> e=[cmd computeCommandEncoder];
    if(!e){NSLog(@"浅瀬 初期化失敗 [relief]");return NO;}
    [e setComputePipelineState:bake];
    const uint32_t bark=i==Bark;
    [e setBytes:&bark length:sizeof(bark) atIndex:0];
    [e setTexture:src atIndex:0];
    [e setTexture:_albedo[i] atIndex:1];
    [e setTexture:_detail[i] atIndex:2];
    [e dispatchThreadgroups:MTLSizeMake((tile.width+7)/8,(tile.height+7)/8,1)
       threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [e endEncoding];
    id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
    if(!blit){NSLog(@"浅瀬 初期化失敗 [relief mipmaps]");return NO;}
    [blit generateMipmapsForTexture:_albedo[i]];
    [blit generateMipmapsForTexture:_detail[i]];
    [blit endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    if(cmd.status!=MTLCommandBufferStatusCompleted){NSLog(@"%@",cmd.error);return NO;}
    return YES;
}
// Cover the 8.8 x 22 m central pavement at 4 mm spacing. The road
// extensions beyond this map use the same analytic cracks as before.
- (BOOL)bakeCracks:(id<MTLComputePipelineState>)bake {
    MTLTextureDescriptor *map=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR8Unorm
        width:2200 height:5504 mipmapped:NO];
    map.storageMode=MTLStorageModePrivate;
    map.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _cracks=[_device newTextureWithDescriptor:map];
    if(!_cracks)return NO;
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    id<MTLComputeCommandEncoder> e=[cmd computeCommandEncoder];
    if(!e)return NO;
    [e setComputePipelineState:bake];
    [e setTexture:_cracks atIndex:0];
    [e dispatchThreadgroups:MTLSizeMake(map.width/8,map.height/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [e endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    if(cmd.status!=MTLCommandBufferStatusCompleted){NSLog(@"%@",cmd.error);return NO;}
    return YES;
}
- (BOOL)buildPipelines:(NSString *)source relief:(id<MTLComputePipelineState> *)relief
                cracks:(id<MTLComputePipelineState> *)cracks audit:(BOOL)audit {
    _aa=[_device supportsTextureSampleCount:2]?2:4;
    _mirrorAA=[_device supportsTextureSampleCount:4]?4:_aa;
    NSError *error=nil;
    double start=audit?CACurrentMediaTime():0;
    id<MTLLibrary> lib=[_device newLibraryWithSource:source options:nil error:&error];
    if(!lib){NSLog(@"%@",error);return NO;}
    if(audit)printf("library,asase,%.4f\n",(CACurrentMediaTime()-start)*1000.);
    id<MTLComputePipelineState> (^kernel)(NSString *)=^id<MTLComputePipelineState>(NSString *name) {
        id<MTLFunction> fn=[lib newFunctionWithName:name];
        if(!fn){NSLog(@"Missing Metal function %@",name);return nil;}
        NSError *failure=nil;
        double t=audit?CACurrentMediaTime():0;
        id<MTLComputePipelineState> result=[self.device newComputePipelineStateWithFunction:fn error:&failure];
        if(audit)printf("compute,%s,%.4f\n",name.UTF8String,(CACurrentMediaTime()-t)*1000.);
        if(!result)NSLog(@"%@: %@",name,failure);
        return result;
    };
    if(!(*relief=kernel(@"bakeRelief")))return NO;
    if(!(*cracks=kernel(@"bakeCracks")))return NO;
    if(!(_prepareWind=kernel(@"prepareWind")))return NO;
    if(!(_makeWaves=kernel(@"waveField")))return NO;
    if(!(_bendPlants=kernel(@"plantWind")))return NO;
    if(!(_makeNoise=kernel(@"makeCloudNoise")))return NO;
    if(!(_makeDome=kernel(@"makeDome")))return NO;
    if(!(_extractSun=kernel(@"extractSun")))return NO;
    if(!(_adapt=kernel(@"adaptEye")))return NO;
    const NSUInteger samples[]={
        [SingleSample]=1, [SceneSamples]=_aa, [MirrorSamples]=_mirrorAA
    };
    for(int k=0;k<Stages;k++){
        const ShorePipeline spec=pipelines[k];
        if(!spec.vertex){NSLog(@"Missing shore pipeline %d",k);return NO;}
        MTLRenderPipelineDescriptor *p=[MTLRenderPipelineDescriptor new];
        p.vertexFunction=[lib newFunctionWithName:@(spec.vertex)];
        if(spec.fragment)p.fragmentFunction=[lib newFunctionWithName:@(spec.fragment)];
        if(!p.vertexFunction || (spec.fragment && !p.fragmentFunction)){
            NSLog(@"Missing Metal function %s",p.vertexFunction?spec.fragment:spec.vertex);
            return NO;
        }
        if(spec.depth!=NoDepth)p.depthAttachmentPixelFormat=depth;
        p.rasterSampleCount=samples[spec.samples];
        MTLRenderPipelineColorAttachmentDescriptor *a=p.colorAttachments[0];
        a.pixelFormat=spec.color;
        if(spec.blend==AddColor){
            // Both optical depths and signed changes in sand height add in any order.
            a.blendingEnabled=YES;
            a.sourceRGBBlendFactor=MTLBlendFactorOne;
            a.destinationRGBBlendFactor=MTLBlendFactorOne;
        }
        if(spec.blend==OverRGB){
            a.blendingEnabled=YES;
            a.sourceRGBBlendFactor=MTLBlendFactorSourceAlpha;
            a.destinationRGBBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
            // Preserve the underlying height channel for water coverage.
            a.writeMask=MTLColorWriteMaskRed|MTLColorWriteMaskGreen|MTLColorWriteMaskBlue;
        }
        start=audit?CACurrentMediaTime():0;
        _pipes[k]=[_device newRenderPipelineStateWithDescriptor:p error:&error];
        if(audit)printf("render,%s,%s,%.4f\n",spec.vertex,spec.fragment?:"depth",(CACurrentMediaTime()-start)*1000.);
        if(!_pipes[k]){NSLog(@"%s / %s: %@",spec.vertex,spec.fragment?:"depth",error);return NO;}
    }
    return YES;
}
- (BOOL)prepare:(NSString *)source vertices:(const AquaVertex *)v count:(size_t)n
       indices:(const uint32_t *)indices ranges:(const AquaShoreRanges *)ranges
        images:(const AquaShoreImages *)images
     waterline:(const uint8_t *)line width:(size_t)width height:(size_t)height
        bounce:(const uint8_t *)bounce length:(size_t)bounceBytes {
    _device=MTLCreateSystemDefaultDevice();
    _queue=[_device newCommandQueue];
    if(!_queue)return NO;
    MTLTextureDescriptor *bank=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRG8Unorm
                                                          width:width height:height mipmapped:NO];
    bank.usage=MTLTextureUsageShaderRead;
    bank.storageMode=MTLStorageModeShared;
    _waterline=[_device newTextureWithDescriptor:bank];
    if(!_waterline)return NO;
    [_waterline replaceRegion:MTLRegionMake2D(0,0,width,height) mipmapLevel:0 withBytes:line bytesPerRow:2*width];
    if(bounce || bounceBytes){
        const BOOL study=bounceBytes==4*768*640;
        const NSUInteger w=study?768:1024,h=study?640:2688;
        if(!bounce || bounceBytes!=4*w*h)return NO;
        MTLTextureDescriptor *map=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                                                      width:w height:h mipmapped:NO];
        map.usage=MTLTextureUsageShaderRead;
        map.storageMode=MTLStorageModeShared;
        _bankLight=[_device newTextureWithDescriptor:map];
        if(!_bankLight)return NO;
        [_bankLight replaceRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0 withBytes:bounce bytesPerRow:4*w];
    }
    _ranges=*ranges;
    _vertices=[_device newBufferWithBytes:v length:n*sizeof(*v) options:MTLResourceStorageModeShared];
    _indices=[_device newBufferWithBytes:indices length:_ranges.end*sizeof(*indices) options:MTLResourceStorageModeShared];
    _shadow=[self texture:depth w:2048 h:2048 samples:1];
    // One small sun-space tile per swimmer, independent of camera zoom.
    _membranes=[self texture:pipelines[Membranes].color w:384*AquaSwimWakes h:384 samples:1];
    _cache=emptyCache;
    _prints=[self texture:pipelines[Footprints].color w:AquaTrackTile*AquaTrackColumns
                        h:AquaTrackTile*(AquaCrawlers/AquaTrackColumns) samples:1];
    if(!_membranes || !_prints)return NO;
    id<MTLComputePipelineState> bake=nil, cracks=nil;
    if(![self buildPipelines:source relief:&bake cracks:&cracks audit:NO])return NO;
    _zinc=[self surfaceImage:images->zinc];
    _plates=[self surfaceImage:images->plates];
    _sprigs=[self surfaceImage:images->sprigs];
    _danchi=[self surfaceImage:images->danchi];
    _cuticle=[self surfaceImage:images->cuticle];
    _fallen=[self surfaceImage:images->fallen];
    if(![self uploadProbes:images->probes] || ![self uploadRelief:images->relief])return NO;
    if(!_zinc || !_plates || !_sprigs || !_danchi || !_cuticle || !_fallen ||
       ![self bakeSurface:images->concrete index:Concrete pipeline:bake] ||
       ![self bakeSurface:images->asphalt index:Asphalt pipeline:bake] ||
       ![self bakeSurface:images->silt index:Silt pipeline:bake] ||
       ![self bakeSurface:images->bark index:Bark pipeline:bake] ||
       ![self bakeSurface:images->humus index:Humus pipeline:bake] ||
       ![self bakeCracks:cracks])return NO;
    _windPackets=[_device newBufferWithLength:sizeof(AquaWindPacket)*AquaGustSlots*AquaPacketsPerGust
                                      options:MTLResourceStorageModePrivate];
    if(!_windPackets)return NO;
    MTLTextureDescriptor *field=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:hdr width:WaveSize height:WaveSize mipmapped:NO];
    field.storageMode=MTLStorageModePrivate;
    field.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _slope=[_device newTextureWithDescriptor:field];
    _curvature=[_device newTextureWithDescriptor:field];
    if(!_slope || !_curvature)return NO;
    field.width=128;
    field.height=192;
    _wind=[_device newTextureWithDescriptor:field];
    if(!_wind)return NO;
    const float initial[]={-1.f,1.f,0.f,1.f};
    _exposure=[_device newBufferWithBytes:initial length:sizeof(initial) options:MTLResourceStorageModeShared];
    const float startFocus=0.f;
    _focus=[_device newBufferWithBytes:&startFocus length:sizeof(startFocus) options:MTLResourceStorageModeShared];
    if(!_exposure || !_focus)return NO;
    MTLTextureDescriptor *bloom=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR16Float
        width:BloomSize height:BloomSize mipmapped:YES];
    bloom.storageMode=MTLStorageModePrivate;
    bloom.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _bloom=[_device newTextureWithDescriptor:bloom];
    if(!_bloom)return NO;
    MTLTextureDescriptor *noise=[MTLTextureDescriptor new];
    noise.textureType=MTLTextureType3D;
    noise.width=noise.height=noise.depth=NoiseSize;
    noise.pixelFormat=MTLPixelFormatRG8Unorm;
    noise.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    noise.storageMode=MTLStorageModePrivate;
    _cloudNoise=[_device newTextureWithDescriptor:noise];
    if(!_cloudNoise)return NO;
    MTLTextureDescriptor *map=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm width:DomeSize height:DomeSize mipmapped:NO];
    map.storageMode=MTLStorageModePrivate;
    map.usage=noise.usage;
    for(int i=0;i<3;i++){
        _dome[i]=[_device newTextureWithDescriptor:map];
        if(!_dome[i])return NO;
    }
    MTLDepthStencilDescriptor *d=[MTLDepthStencilDescriptor new];
    // The camera and its reflection use reversed Z. The orthographic
    // shadow map retains the height convention of shadowPosition().
    d.depthCompareFunction=MTLCompareFunctionGreaterEqual;
    _read=[_device newDepthStencilStateWithDescriptor:d];
    d.depthWriteEnabled=YES;
    _write=[_device newDepthStencilStateWithDescriptor:d];
    d.depthCompareFunction=MTLCompareFunctionLessEqual;
    _sunWrite=[_device newDepthStencilStateWithDescriptor:d];
    return _read && _write && _sunWrite && _vertices && _indices && _shadow;
}
// Only the resolved reflection survives this pass. Keep its multisample
// attachments in tile memory on Apple GPUs.
- (id<MTLTexture>)mirrorTarget:(MTLPixelFormat)format {
    MTLTextureDescriptor *t=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format
                                       width:_mirror.width height:_mirror.height mipmapped:NO];
    t.textureType=MTLTextureType2DMultisample;
    t.sampleCount=_mirrorAA;
    t.usage=MTLTextureUsageRenderTarget;
    t.storageMode=[_device supportsFamily:MTLGPUFamilyApple1]?MTLStorageModeMemoryless:MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:t];
}
- (void)discardTargets {
    _mirror=nil;
    _mirrorSamples=nil;
    _mirrorZ=nil;
    _worldZ=nil;
    _sceneZ=nil;
    _shafts=nil;
    _samples=nil;
    _world=nil;
    _lensImage=nil;
    _road=nil;
    _cache.stillFrames=0;
}

- (BOOL)makeTargets:(NSUInteger)w height:(NSUInteger)h {
    MTLTextureDescriptor *mirror=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:hdr
                                    width:(w+1)/2 height:(h+1)/2 mipmapped:YES];
    // Ripple minification only needs the first few levels.
    mirror.mipmapLevelCount=MIN(mirror.mipmapLevelCount,4);
    mirror.storageMode=MTLStorageModePrivate;
    mirror.usage=MTLTextureUsageRenderTarget|MTLTextureUsageShaderRead;
    _mirror=FRAME_STAGE(_status,"mirror",[_device newTextureWithDescriptor:mirror]);
    if(!_mirror)return NO;
    _mirrorSamples=FRAME_STAGE(_status,"mirrorSamples",[self mirrorTarget:hdr]);
    if(!_mirrorSamples)return NO;
    _mirrorZ=FRAME_STAGE(_status,"mirrorZ",[self mirrorTarget:depth]);
    if(!_mirrorZ)return NO;
    _worldZ=FRAME_STAGE(_status,"worldZ",[self texture:depth w:w h:h samples:_aa]);
    if(!_worldZ)return NO;
    _sceneZ=FRAME_STAGE(_status,"sceneZ",[self texture:depth w:w h:h samples:1]);
    if(!_sceneZ)return NO;
    _shafts=FRAME_STAGE(_status,"shafts",[self texture:pipelines[Shafts].color w:(w+2)/3 h:(h+2)/3 samples:1]);
    if(!_shafts)return NO;
    _samples=FRAME_STAGE(_status,"samples",[self texture:hdr w:w h:h samples:_aa]);
    if(!_samples)return NO;
    _world=FRAME_STAGE(_status,"world",[self texture:hdr w:w h:h samples:1]);
    return _world!=nil;
}

- (BOOL)sizeFor:(id<MTLTexture>)color {
    NSUInteger w=color.width,h=color.height;
    _status.stage="target";
    if(!w || !h)return NO;
    if(_world.width==w && _world.height==h)return YES;
    // Release the old size first to avoid retaining two full sets on resize.
    // Never leave a partial set visible, even if the window goes back to its old size.
    [self discardTargets];
    if([self makeTargets:w height:h])return YES;
    [self discardTargets];
    return NO;
}
- (void)bind:(ShoreStage)stage encoder:(id<MTLRenderCommandEncoder>)encoder {
    [encoder setRenderPipelineState:_pipes[stage]];
    switch(pipelines[stage].depth){
        case ShadowWrite: [encoder setDepthStencilState:_sunWrite]; break;
        case SceneWrite: [encoder setDepthStencilState:_write]; break;
        case SceneRead: [encoder setDepthStencilState:_read]; break;
        case DepthAttached: // Sky is first on a fresh encoder.
        case NoDepth: break;
    }
}
- (void)mesh:(id<MTLRenderCommandEncoder>)enc from:(NSUInteger)a to:(NSUInteger)b {
    [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:b-a indexType:MTLIndexTypeUInt32
                   indexBuffer:_indices indexBufferOffset:sizeof(uint32_t)*a];
}
- (BOOL)draw:(id<MTLRenderCommandEncoder>)e from:(NSUInteger)a to:(NSUInteger)b view:(AquaView)view frame:(const AquaFrame *)frame {
    AquaVisible visible;
    _status.stage="shore_visible";
    if(!shore_visible(_state,frame,view,a,b,&visible,sizeof(visible)))return NO;
    if(visible.spanCount>(b-a)/3 || (visible.spanCount && !visible.spans))return NO;
    // Consume the entire borrow here. mesh: only records Metal commands.
    size_t cursor=a;
    for(size_t i=0;i<visible.spanCount;i++){
        size_t start=visible.spans[i][0],end=visible.spans[i][1];
        if(start<cursor || end<=start || end>b || start%3 || end%3)return NO;
        [self mesh:e from:start to:end];
        cursor=end;
    }
    return YES;
}
// Two complete sky maps are shared by the sky and puddles. Build the
// third one in strips during the interval before it will first be sampled.
- (BOOL)updateSky:(id<MTLCommandBuffer>)cmd frame:(AquaFrame *)frame cache:(ShoreCache *)cache {
    float clock=frame->eyeTime[3]/SkyInterval;
    int epoch=(int)clock;
    float fraction=clock-epoch;
    frame->focus[0]=fraction;
    frame->focus[1]=SkyInterval;
    BOOL fresh=cache->skyEpoch<0;
    BOOL reset=fresh;
    if(epoch!=cache->skyEpoch){
        // At a normal transition the previous pair's second map and the
        // completed strips already contain the two times we need.
        reset=fresh || epoch!=cache->skyEpoch+1 || cache->rowsReady!=DomeSize;
        cache->skyEpoch=epoch;
        cache->rowsReady=0;
    }
    // Finish at least one maximum simulation step (0.1 s) before the swap.
    float progress=fraction*SkyInterval/(SkyInterval-.11f);
    uint32_t rows=MIN(DomeSize,((uint32_t)(progress*DomeSize)/8+1)*8);
    if(!reset && rows<=cache->rowsReady)return YES;
    id<MTLComputeCommandEncoder> e=FRAME_STAGE(_status,"sky",[cmd computeCommandEncoder]);
    if(!e)return NO;
    if(fresh){
        [e setComputePipelineState:_makeNoise];
        [e setTexture:_cloudNoise atIndex:0];
        [e dispatchThreadgroups:MTLSizeMake(NoiseSize/8,NoiseSize/4,NoiseSize/4) threadsPerThreadgroup:MTLSizeMake(8,4,4)];
    }
    [e setComputePipelineState:_makeDome];
    [e setTexture:_cloudNoise atIndex:0];
    for(int i=reset?0:2;i<=2;i++){
        uint32_t start=i==2?cache->rowsReady:0, end=i==2?rows:DomeSize;
        float sun[4]={frame->light[0],frame->light[1],frame->light[2],(epoch+i)*SkyInterval};
        [e setTexture:_dome[(epoch+i)%3] atIndex:1];
        [e setBytes:sun length:sizeof(sun) atIndex:0];
        [e setBytes:&start length:sizeof(start) atIndex:1];
        [e dispatchThreadgroups:MTLSizeMake(DomeSize/8,(end-start)/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    }
    [e endEncoding];
    cache->rowsReady=rows;
    return YES;
}
- (void)bindSky:(id<MTLRenderCommandEncoder>)e epoch:(int)epoch {
    [e setFragmentTexture:_dome[epoch%3] atIndex:2];
    [e setFragmentTexture:_dome[(epoch+1)%3] atIndex:3];
}
// Never quantize a slow pan into a stationary view. Reuse only the
// material under exactly the same projection, eye and sun direction.
- (BOOL)roadReady:(id<MTLCommandBuffer>)cmd frame:(const AquaFrame *)f model:(const AquaModelDraw *)model cache:(ShoreCache *)cache {
    if(memcmp(cache->roadView.eyeTime,f->eyeTime,3*sizeof(float)) ||
       memcmp(cache->roadView.forward,f->forward,sizeof(f->forward)) ||
       memcmp(cache->roadView.rightAspect,f->rightAspect,sizeof(f->rightAspect)) ||
       memcmp(cache->roadView.upTan,f->upTan,sizeof(f->upTan)) ||
       memcmp(cache->roadView.light,f->light,3*sizeof(float))){
        cache->roadView=*f;
        cache->stillFrames=0;
        return NO;
    }
    if(f->forward[1]>f->upTan[3])return NO;
    if(cache->stillFrames>=8)return YES;
    if(cache->stillFrames<7){cache->stillFrames++;return NO;}
    // The cache is optional. Draw the live road on failure, and try again
    // next frame without counting an unsubmitted bake as ready.
    if(!_road)_road=FRAME_STAGE(_roadStatus,"road",[self texture:hdr w:_world.width h:_world.height samples:_aa]);
    if(!_road){frameResult(&_roadStatus,@"浅瀬 路面",_world,NO);return NO;}
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=_road;
    pass.colorAttachments[0].loadAction=MTLLoadActionDontCare;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    pass.depthAttachment.texture=_worldZ;
    pass.depthAttachment.loadAction=MTLLoadActionClear;
    pass.depthAttachment.clearDepth=0.;
    pass.depthAttachment.storeAction=MTLStoreActionDontCare;
    id<MTLRenderCommandEncoder> e=FRAME_STAGE(_roadStatus,"bakeRoad",[cmd renderCommandEncoderWithDescriptor:pass]);
    frameResult(&_roadStatus,@"浅瀬 路面",_world,e!=nil);
    if(!e)return NO;
    [self bind:BakeRoad encoder:e];
    [self bindRelief:e];
    [e setFragmentTexture:_cracks atIndex:24];
    [e setVertexTexture:_wind atIndex:0];
    [e setVertexBuffer:_vertices offset:0 atIndex:0];
    [e setVertexBytes:f length:sizeof(*f) atIndex:1];
    [e setVertexBytes:model->poses length:sizeof(model->poses) atIndex:2];
    [e setFragmentBytes:f length:sizeof(*f) atIndex:1];
    [e setFragmentTexture:_albedo[Asphalt] atIndex:8];
    [e setFragmentTexture:_detail[Asphalt] atIndex:9];
    [e setFragmentTexture:_albedo[Silt] atIndex:10];
    [e setFragmentTexture:_detail[Silt] atIndex:11];
    [e setFragmentTexture:_albedo[Humus] atIndex:12];
    [e setFragmentTexture:_detail[Humus] atIndex:13];
    BOOL drawn=[self draw:e from:_ranges.pavementStart to:_ranges.detailsStart view:AquaViewWorld frame:f];
    [e endEncoding];
    if(!drawn)return NO;
    cache->stillFrames=8;
    return YES;
}

// Rebuild the height patches only when the fixed contact clock advances.
// No readback and no dependence on the previous frame or its camera.
- (BOOL)trackSand:(id<MTLCommandBuffer>)cmd time:(float)t cache:(ShoreCache *)cache {
    int tick=(int)floorf(t*AquaContactHz);
    if(tick==cache->printTick)return YES;
    AquaTracks tracks;
    _status.stage="shore_tracks";
    if(!shore_tracks(_state,&tracks,sizeof(tracks)))return NO;
    memcpy(cache->patches,tracks.patches,sizeof(tracks.patches));
    size_t count=tracks.imprintCount;
    if(count>SIZE_MAX/sizeof(AquaImprint) || (count && !tracks.imprints))return NO;
    // newBufferWithBytes copies the slice before the next Rust callback.
    id<MTLBuffer> instances=nil;
    if(count){
        instances=FRAME_STAGE(_status,"imprints",[_device newBufferWithBytes:tracks.imprints length:sizeof(AquaImprint)*count options:MTLResourceStorageModeShared]);
        if(!instances)return NO;
    }
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=_prints;
    pass.colorAttachments[0].loadAction=MTLLoadActionClear;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> e=FRAME_STAGE(_status,"footprints",[cmd renderCommandEncoderWithDescriptor:pass]);
    if(!e)return NO;
    if(count){
        float now=(float)tick/AquaContactHz;
        [self bind:Footprints encoder:e];
        [e setVertexBuffer:instances offset:0 atIndex:0];
        [e setVertexBytes:&now length:sizeof(now) atIndex:1];
        [e drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4 instanceCount:count];
    }
    [e endEncoding];
    cache->printTick=tick;
    return YES;
}

- (id<MTLCommandBuffer>)render:(id<MTLTexture>)color delta:(float)dt capture:(AquaFrame *)out cached:(bool *)reuse {
    if(![self sizeFor:color]){
        frameResult(&_status,@"浅瀬",color,NO);
        return nil;
    }
    ShoreCache next=_cache;
    id<MTLCommandBuffer> cmd=[self encode:color delta:dt capture:out cached:reuse cache:&next];
    frameResult(&_status,@"浅瀬",color,cmd!=nil);
    // All three callers immediately submit a non-nil buffer on this queue.
    if(cmd){
        _cache=next;
        shore_accept_view(_state);
    }
    return cmd;
}

- (id<MTLCommandBuffer>)encode:(id<MTLTexture>)color delta:(float)dt capture:(AquaFrame *)out
                       cached:(bool *)reuse cache:(ShoreCache *)cache {
    id<MTLCommandBuffer> cmd=FRAME_STAGE(_status,"command",[_queue commandBuffer]);
    if(!cmd)return nil;
    AquaShoreDraw draw;
    _status.stage="shore_tick";
    if(!shore_tick(_state,dt,(float)color.width/color.height,&draw,sizeof(draw))
       || draw.plumeCount>AquaSiltCapacity)return nil;
    AquaFrame frame=draw.model.frame;
    if(out)*out=frame;
    // Move the sun's projection by whole texels. Otherwise a stationary
    // branch is rasterized at a different subpixel phase with every step.
    float pitch=2.f*frame.lightRight[3]/_shadow.width;
    frame.lightRight[0]=roundf(frame.lightRight[0]/pitch)*pitch;
    frame.lightRight[2]=roundf(frame.lightRight[2]/pitch)*pitch;
    if(![self trackSand:cmd time:frame.eyeTime[3] cache:cache])return nil;
    if(![self updateSky:cmd frame:&frame cache:cache])return nil;
    // Near the horizon very little of the field would be visible. Keep
    // using direct evaluation there, including when looking up at the sky.
    float coverage=fminf(1.f,fmaxf(0.f,(-frame.forward[1]-.18f)/.11f));
    frame.focus[3]=coverage*coverage*(3.f-2.f*coverage);
    // The canopy still moves when the water is entirely out of view.
    id<MTLComputeCommandEncoder> wind=FRAME_STAGE(_status,"wind",[cmd computeCommandEncoder]);
    if(!wind)return nil;
    [wind setBytes:&frame length:sizeof(frame) atIndex:0];
    // Even at grazing angles, water outside the cached grid needs the packets.
    [wind setBuffer:_windPackets offset:0 atIndex:1];
    [wind setComputePipelineState:_prepareWind];
    [wind dispatchThreadgroups:MTLSizeMake(1,1,1)
        threadsPerThreadgroup:MTLSizeMake(AquaGustSlots*AquaPacketsPerGust,1,1)];
    [wind setComputePipelineState:_bendPlants];
    [wind setTexture:_wind atIndex:0];
    [wind dispatchThreadgroups:MTLSizeMake(_wind.width/8,_wind.height/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    if(frame.focus[3]>0.f){
        [wind setComputePipelineState:_makeWaves];
        [wind setTexture:_slope atIndex:0];
        [wind setTexture:_curvature atIndex:1];
        [wind setTexture:_waterline atIndex:2];
        [wind dispatchThreadgroups:MTLSizeMake(_slope.width/8,_slope.height/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    }
    [wind endEncoding];
    BOOL ready=cache->stillFrames>=8;
    BOOL cached=[self roadReady:cmd frame:&frame model:&draw.model cache:cache];
    if(reuse)*reuse=cached && ready;
    MTLRenderPassDescriptor *film=[MTLRenderPassDescriptor renderPassDescriptor];
    film.colorAttachments[0].texture=_membranes;
    film.colorAttachments[0].loadAction=MTLLoadActionClear;
    film.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> lobes=FRAME_STAGE(_status,"membranes",[cmd renderCommandEncoderWithDescriptor:film]);
    if(!lobes)return nil;
    [self bind:Membranes encoder:lobes];
    [lobes setVertexBuffer:_vertices offset:0 atIndex:0];
    [lobes setVertexBytes:&frame length:sizeof(frame) atIndex:1];
    [lobes setVertexBytes:draw.model.poses length:sizeof(draw.model.poses) atIndex:2];
    [self mesh:lobes from:_ranges.translucentStart to:_ranges.end];
    [lobes endEncoding];
    for(size_t i=0;i<sizeof(scenePasses)/sizeof(scenePasses[0]);i++){
        const ShorePass pass=scenePasses[i];
        const BOOL shadow=pass.view==AquaViewShadow, mirror=pass.view==AquaViewMirror;
        const BOOL world=pass.view==AquaViewWorld;
        MTLRenderPassDescriptor *p=[MTLRenderPassDescriptor renderPassDescriptor];
        p.depthAttachment.texture=shadow?_shadow:mirror?_mirrorZ:_worldZ;
        p.depthAttachment.loadAction=MTLLoadActionClear;
        p.depthAttachment.clearDepth=shadow?1.:0.;
        p.depthAttachment.storeAction=shadow?MTLStoreActionStore:MTLStoreActionDontCare;
        if(!shadow){
            p.colorAttachments[0].texture=mirror?_mirrorSamples:_samples;
            p.colorAttachments[0].loadAction=MTLLoadActionClear;
            p.colorAttachments[0].clearColor=mirror?MTLClearColorMake(0.,0.,0.,0.):MTLClearColorMake(0.61,0.8,1.,-9.);
            p.colorAttachments[0].resolveTexture=mirror?_mirror:_world;
            p.colorAttachments[0].storeAction=MTLStoreActionMultisampleResolve;
            if(world){
                p.depthAttachment.resolveTexture=_sceneZ;
                p.depthAttachment.depthResolveFilter=MTLMultisampleDepthResolveFilterMax;
                p.depthAttachment.storeAction=MTLStoreActionMultisampleResolve;
            }
        }
        id<MTLRenderCommandEncoder> e=FRAME_STAGE(_status,pass.label,[cmd renderCommandEncoderWithDescriptor:p]);
        if(!e)return nil;
        [e setVertexTexture:_wind atIndex:0];
        [e setVertexBuffer:_vertices offset:0 atIndex:0];
        [e setVertexBytes:&frame length:sizeof(frame) atIndex:1];
        [e setVertexBytes:draw.model.poses length:sizeof(draw.model.poses) atIndex:2];
        if(!mirror){
            [e setVertexBytes:&draw.model.feet length:sizeof(draw.model.feet) atIndex:4];
            [e setVertexBytes:&draw.model.plates length:sizeof(draw.model.plates) atIndex:5];
        }
        if(!shadow){
            [e setFragmentTexture:_albedo[Bark] atIndex:16];
            [e setFragmentTexture:_detail[Bark] atIndex:17];
            [e setFragmentTexture:_cuticle atIndex:18];
            [e setFragmentTexture:_fallen atIndex:23];
            [self bindRelief:e];
            if(_probes){
                const uint32_t enabled=!_bankOff && !_probeOff;
                [e setFragmentTexture:_probes atIndex:26];
                [e setFragmentBytes:&enabled length:sizeof(enabled) atIndex:8];
            }
            if(_bankLight)[e setFragmentTexture:(_bankOff?_black:_bankLight) atIndex:25];
            [e setFragmentBuffer:_windPackets offset:0 atIndex:7];
            [e setFragmentTexture:_curvature atIndex:14];
            [e setFragmentTexture:_waterline atIndex:15];
            [e setFragmentTexture:_shadow atIndex:0];
            [e setFragmentTexture:_membranes atIndex:21];
            [e setFragmentTexture:_prints atIndex:22];
            [e setFragmentBytes:cache->patches length:sizeof(cache->patches) atIndex:3];
            const uint32_t reflection=mirror;
            [e setFragmentBytes:&reflection length:sizeof(reflection) atIndex:4];
            [e setFragmentBytes:draw.shadows length:sizeof(draw.shadows) atIndex:2];
            [e setFragmentTexture:_danchi atIndex:1];
            [e setFragmentTexture:_albedo[Concrete] atIndex:4];
            [e setFragmentTexture:_detail[Concrete] atIndex:5];
            [e setFragmentTexture:_zinc atIndex:6];
            [e setFragmentTexture:_plates atIndex:7];
            [e setFragmentTexture:_albedo[Asphalt] atIndex:8];
            [e setFragmentTexture:_detail[Asphalt] atIndex:9];
            [e setFragmentTexture:_albedo[Silt] atIndex:10];
            [e setFragmentTexture:_detail[Silt] atIndex:11];
            [e setFragmentTexture:_albedo[Humus] atIndex:12];
            [e setFragmentTexture:_detail[Humus] atIndex:13];
            [self bindSky:e epoch:cache->skyEpoch];
            [e setFragmentBytes:&frame length:sizeof(frame) atIndex:1];
            if(world){
                [self bind:Sky encoder:e];
                [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
            }
        }
        [self bind:pass.solid encoder:e];
        // The substrate receives shadows. Only scenery above water reflects.
        if(![self draw:e from:0 to:_ranges.foliageStart view:pass.view frame:&frame]){[e endEncoding];return nil;}
        if(shadow && ![self draw:e from:_ranges.detailsStart to:_ranges.end view:pass.view frame:&frame]){[e endEncoding];return nil;}
        if(world){
            [self bind:cached?LitRoad:LiveRoad encoder:e];
            if(cached)[e setFragmentTexture:_road atIndex:19];
            else [e setFragmentTexture:_cracks atIndex:24];
            if(![self draw:e from:_ranges.pavementStart to:_ranges.detailsStart view:pass.view frame:&frame]){[e endEncoding];return nil;}
            [self bind:pass.solid encoder:e];
            if(![self draw:e from:_ranges.detailsStart to:_ranges.translucentStart view:pass.view frame:&frame]){[e endEncoding];return nil;}
        }
        // Keep alpha testing out of the opaque scene, including the depth-only pass.
        [self bind:pass.leaves encoder:e];
        [e setFragmentTexture:_sprigs atIndex:1];
        if(![self draw:e from:_ranges.foliageStart to:_ranges.pavementStart view:pass.view frame:&frame]){[e endEncoding];return nil;}
        if(world){
            // Behind the transparent lobes. Reuse world depth, lighting
            // and refraction, leaving physical height and depth untouched.
            size_t count=draw.plumeCount;
            if(count){
                [self bind:Sediment encoder:e];
                [e setFragmentTexture:_cloudNoise atIndex:20];
                [e setVertexBytes:draw.plumes length:count*sizeof(AquaPlume) atIndex:3];
                [e drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4
                    instanceCount:count*4*AquaMotesPerSite];
            }
            [self bind:Wings encoder:e];
            if(![self draw:e from:_ranges.translucentStart to:_ranges.end view:pass.view frame:&frame]){[e endEncoding];return nil;}
        }
        [e endEncoding];
    }
    if(_mirror.mipmapLevelCount>1){
        id<MTLBlitCommandEncoder> mip=FRAME_STAGE(_status,"reflection mipmaps",[cmd blitCommandEncoder]);
        if(!mip)return nil;
        [mip generateMipmapsForTexture:_mirror];
        [mip endEncoding];
    }
    MTLRenderPassDescriptor *air=[MTLRenderPassDescriptor renderPassDescriptor];
    air.colorAttachments[0].texture=_shafts;
    air.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> scatter=FRAME_STAGE(_status,"light shafts",[cmd renderCommandEncoderWithDescriptor:air]);
    if(!scatter)return nil;
    [self bind:Shafts encoder:scatter];
    [scatter setFragmentBytes:&frame length:sizeof(frame) atIndex:1];
    [scatter setFragmentTexture:_shadow atIndex:0];
    [scatter setFragmentTexture:_sceneZ atIndex:1];
    [self bindSky:scatter epoch:cache->skyEpoch];
    [scatter drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [scatter endEncoding];
    // Meter the unexposed scene even during A/B comparisons. The queue
    // orders updates to the same small history buffer across frames.
    id<MTLComputeCommandEncoder> meter=FRAME_STAGE(_status,"adaptation",[cmd computeCommandEncoder]);
    if(!meter)return nil;
    [meter setComputePipelineState:_adapt];
    [meter setBytes:&frame length:sizeof(frame) atIndex:0];
    [meter setBuffer:_exposure offset:0 atIndex:1];
    // A positive distance locks to the orbit subject. Smooth autofocus
    // with real frame time so looking around still works while paused.
    const float lens[]={shore_focus_distance(_state),dt>0.f?1.f-expf(-dt*9.f):1.f};
    [meter setBytes:lens length:sizeof(lens) atIndex:2];
    [meter setBuffer:_focus offset:0 atIndex:3];
    [meter setTexture:_world atIndex:0];
    [meter setTexture:_mirror atIndex:1];
    [meter setTexture:_sceneZ atIndex:2];
    [meter dispatchThreadgroups:MTLSizeMake(1,1,1) threadsPerThreadgroup:MTLSizeMake(256,1,1)];
    [meter endEncoding];
    if(frame.focus[2]>0.){
        // The resolved HDR image includes partial visibility along wire and leaf edges.
        id<MTLComputeCommandEncoder> highlights=FRAME_STAGE(_status,"highlights",[cmd computeCommandEncoder]);
        if(!highlights)return nil;
        [highlights setComputePipelineState:_extractSun];
        [highlights setBytes:&frame length:sizeof(frame) atIndex:0];
        [highlights setTexture:_world atIndex:0];
        [highlights setTexture:_bloom atIndex:1];
        [highlights dispatchThreadgroups:MTLSizeMake(BloomSize/8,BloomSize/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
        [highlights endEncoding];
        id<MTLBlitCommandEncoder> blur=FRAME_STAGE(_status,"bloom mipmaps",[cmd blitCommandEncoder]);
        if(!blur)return nil;
        [blur generateMipmapsForTexture:_bloom];
        [blur endEncoding];
    }
    BOOL dof=shore_effect_enabled(_state,ShoreDepthOfField);
    if(dof && !_lensImage){
        _lensImage=FRAME_STAGE(_status,"lensImage",[self texture:hdr w:color.width h:color.height samples:1]);
        if(!_lensImage)return nil;
    }
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=dof?_lensImage:color;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> e=FRAME_STAGE(_status,"water",[cmd renderCommandEncoderWithDescriptor:pass]);
    if(!e)return nil;
    [self bindSky:e epoch:cache->skyEpoch];
    [self bind:dof?WaterLens:Water encoder:e];
    if(dof){
        [e setFragmentBuffer:_focus offset:0 atIndex:6];
    }else{
        const float off=0.f;
        [e setFragmentBytes:&off length:sizeof(off) atIndex:6];
    }
    float focusMix=shore_focus_mix(_state);
    [e setFragmentBytes:&focusMix length:sizeof(focusMix) atIndex:5];
    if(shore_effect_enabled(_state,ShoreAdaptation)){
        [e setFragmentBuffer:_exposure offset:0 atIndex:4];
    }else{
        const float neutral[]={0.f,1.f};
        [e setFragmentBytes:neutral length:sizeof(neutral) atIndex:4];
    }
    [e setFragmentBytes:draw.wakes length:sizeof(draw.wakes) atIndex:3];
    [e setFragmentBytes:&draw.waves length:sizeof(draw.waves) atIndex:2];
    [e setFragmentBytes:&frame length:sizeof(frame) atIndex:1];
    [e setFragmentBuffer:_windPackets offset:0 atIndex:7];
    [e setFragmentTexture:_slope atIndex:7];
    [e setFragmentTexture:_waterline atIndex:8];
    [e setFragmentTexture:_shadow atIndex:9];
    [e setFragmentTexture:_world atIndex:0];
    [e setFragmentTexture:_mirror atIndex:1];
    [e setFragmentTexture:_shafts atIndex:4];
    [e setFragmentTexture:_sceneZ atIndex:5];
    [e setFragmentTexture:_bloom atIndex:6];
    [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [e endEncoding];
    if(dof){
        pass.colorAttachments[0].texture=color;
        id<MTLRenderCommandEncoder> lensPass=FRAME_STAGE(_status,"lens",[cmd renderCommandEncoderWithDescriptor:pass]);
        if(!lensPass)return nil;
        [self bind:Develop encoder:lensPass];
        [lensPass setFragmentBytes:&frame length:sizeof(frame) atIndex:1];
        [lensPass setFragmentTexture:_lensImage atIndex:0];
        [lensPass drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [lensPass endEncoding];
    }
    return cmd;
}
- (BOOL)record:(void *)recorder directory:(NSString *)dir {
    id<MTLTexture> target=[self texture:screen w:2304 h:1296 samples:1];
    NSLog(@"Shore Metal allocated %llu bytes, bank %llu bytes",
          (unsigned long long)_device.currentAllocatedSize,(unsigned long long)_bankLight.allocatedSize);
    return captureFrames(recorder,_state,dir,target,_aa,_mirrorAA,
        ^id<MTLCommandBuffer>(float dt,AquaFrame *frame,bool *cached){
            return [self render:target delta:dt capture:frame cached:cached];
        });
}
- (BOOL)save:(NSString *)path {
    NSUInteger w=1600,h=900;
    id<MTLTexture> target=[self texture:screen w:w h:h samples:1];
    id<MTLCommandBuffer> cmd=[self render:target delta:0. capture:NULL cached:NULL];
    if(!cmd)return NO;
    [cmd commit];[cmd waitUntilCompleted];
    if(cmd.status!=MTLCommandBufferStatusCompleted){NSLog(@"%@",cmd.error);return NO;}
    return saveCapture(target,path);
}
- (void)mtkView:(MTKView *)view drawableSizeWillChange:(CGSize)size {}
- (void)drawInMTKView:(MTKView *)view {
    @autoreleasepool {
        // A covered window needs neither a new sky nor a new frame.
        if(!(view.window.occlusionState & NSWindowOcclusionStateVisible)){
            _last=0.;
            return;
        }
        id<CAMetalDrawable> drawable=view.currentDrawable;
        if(!drawable)return;
        [(PathView *)view readController];
        double now=CACurrentMediaTime();
        id<MTLCommandBuffer> cmd=[self render:drawable.texture delta:_last?fmin(now-_last,0.1):0. capture:NULL cached:NULL];
        _last=now;
        if(!cmd)return;
        [cmd addCompletedHandler:^(id<MTLCommandBuffer> done){
            if(done.status!=MTLCommandBufferStatusError)return;
            NSLog(@"浅瀬 GPU 描画失敗 %@",done.error);
            // The GPU may have written only part of a shared texture.
            dispatch_async(dispatch_get_main_queue(),^{self->_cache=emptyCache;});
        }];
        [cmd presentDrawable:drawable];[cmd commit];
    }
}
- (void)toggleDetail:(NSMenuItem *)item {
    if(NSApp.currentEvent.type==NSEventTypeKeyDown && NSApp.currentEvent.isARepeat)return;
    BOOL *off=item.tag==1 ? &_probeOff : &_microOff;
    *off=!*off;
    if(item.tag==2)_cache.stillFrames=0;
    item.state=*off?NSControlStateValueOff:NSControlStateValueOn;
}
- (void)toggleBankLight:(NSMenuItem *)item {
    if(NSApp.currentEvent.type==NSEventTypeKeyDown && NSApp.currentEvent.isARepeat)return;
    _bankOff=!_bankOff;
    item.state=_bankOff?NSControlStateValueOff:NSControlStateValueOn;
}
- (void)applicationDidFinishLaunching:(NSNotification *)note {
    GCController.shouldMonitorBackgroundEvents=NO;
    NSRect rect=NSMakeRect(0,0,1152,648);
    _window=[[NSWindow alloc] initWithContentRect:rect styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|
        NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
    _window.title=@"浅瀬　通学路の水たまりにアノマロカリス";
    _window.minSize=NSMakeSize(480,310);
    _window.releasedWhenClosed=NO;
    PathView *view=[[PathView alloc] initWithFrame:rect device:_device];
    view.shore=self;view.delegate=self;view.colorPixelFormat=screen;
    view.preferredFramesPerSecond=60;
    _window.contentView=view;
    [[NSNotificationCenter defaultCenter] addObserver:view selector:@selector(stopWalking:)
        name:NSWindowDidResignKeyNotification object:_window];
    [[NSNotificationCenter defaultCenter] addObserver:view selector:@selector(stopWalking:)
        name:NSApplicationWillResignActiveNotification object:NSApp];
    [[NSNotificationCenter defaultCenter] addObserver:view selector:@selector(stopWalking:)
        name:NSWindowWillCloseNotification object:_window];
    [view syncMode:shore_event(_state,ShoreClearControls,0,0)];
    NSMenu *bar=[NSMenu new],*app=[[NSMenu alloc]initWithTitle:@"浅瀬"],*camera=[[NSMenu alloc]initWithTitle:@"観察"];
    for(NSMenu *menu in @[app,camera]){
        NSMenuItem *item=[NSMenuItem new];[bar addItem:item];item.submenu=menu;
    }
    [app addItemWithTitle:@"浅瀬を終了" action:@selector(terminate:) keyEquivalent:@"q"];
    void (^add)(ShoreAction,NSString *,NSString *)=^(ShoreAction action,NSString *title,NSString *key){
        NSMenuItem *item=[camera addItemWithTitle:title action:@selector(choose:) keyEquivalent:key];
        item.target=view;item.tag=action;item.keyEquivalentModifierMask=0;
    };
    add(ShoreReset,@"最初の水辺に戻る",@"r");
    add(ShoreSwimmer,@"アノマロカリスを追う",@"1");
    add(ShoreCrawler,@"三葉虫を追う",@"2");
    add(ShoreOverview,@"浅瀬を俯瞰する",@"3");
    add(ShoreStreet,@"通学路を見渡す",@"4");
    add(ShorePause,@"一時停止・再開",@" ");
    add(ShorePrevious,@"前の個体",@"[");
    add(ShoreNext,@"次の個体",@"]");
    add(ShoreWalk,@"一人称で歩く",@"f");
    add(ShoreCrouch,@"しゃがむ／立つ",@"c");
    add(ShorePole,@"手前の電柱に寄る",@"7");
    add(ShoreBend,@"木立とカーブを見渡す",@"8");
    add(ShoreVerge,@"草むらの水際に寄る",@"9");
    add(ShoreCutting,@"切り通しを見上げる",@"0");
    add(ShoreSunbeams,@"木漏れ日を見上げる",@"6");
    add(ShoreSunrise,@"電線越しに朝日を眺める",@"5");
    [camera addItem:[NSMenuItem separatorItem]];
    add(ShoreGrain,@"フィルムグレイン",@"g");
    add(ShoreSpill,@"空の光のにじみ",@"b");
    add(ShoreAdaptation,@"明暗順応",@"e");
    add(ShoreFocusDrift,@"ピントの微細な変動",@"p");
    add(ShoreDepthOfField,@"被写界深度",@"o");
    if(_bankLight){
        // A zero coverage texel switches off only this experiment. It also
        // works with a stationary camera and its cached pavement colours.
        _black=[self texture:screen w:1 h:1 samples:1];
        if(_black){
            const uint32_t zero=0;
            [_black replaceRegion:MTLRegionMake2D(0,0,1,1) mipmapLevel:0 withBytes:&zero bytesPerRow:4];
            NSMenuItem *item=[camera addItemWithTitle:@"間接光" action:@selector(toggleBankLight:) keyEquivalent:@"i"];
            item.target=self;item.keyEquivalentModifierMask=0;item.state=NSControlStateValueOn;
        }
    }
    for(NSInteger tag=1;tag<=2;tag++){
        if(tag==1 ? !_probes : !_micro)continue;
        NSMenuItem *detail=[camera addItemWithTitle:(tag==1?@"生物への照り返し":@"接写の微細な凹凸")
            action:@selector(toggleDetail:) keyEquivalent:(tag==1?@"l":@"m")];
        detail.target=self;detail.keyEquivalentModifierMask=0;detail.tag=tag;detail.state=NSControlStateValueOn;
    }
    [camera addItem:[NSMenuItem separatorItem]];
    for(NSString *hint in @[@"歩行中は WASD とマウスで移動・見回し",@"矢印キー・右ドラッグで移動",@"ドラッグで角度、スクロールで距離を調整",@"水面をクリックして波紋を立てる"])
        [camera addItemWithTitle:hint action:NULL keyEquivalent:@""];
    NSApp.mainMenu=bar;
    [_window center];[_window makeKeyAndOrderFront:nil];[_window makeFirstResponder:view];
    [NSApp activateIgnoringOtherApps:YES];
}
- (void)applicationWillTerminate:(NSNotification *)note {
    [(PathView *)_window.contentView stopWalking:note];
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app {return YES;}
@end

int shore_run(void *state,const char *shader,const AquaVertex *v,size_t n,const uint32_t *indices,
              const AquaShoreRanges *ranges,
              const AquaShoreImages *images,const uint8_t *line,size_t width,size_t height,
              const uint8_t *bounce,size_t bounceBytes,const char *png,void *recorder) {
    @autoreleasepool {
        __attribute__((objc_precise_lifetime)) Shore *shore=[Shore new];
        shore.state=state;
        if(![shore prepare:@(shader) vertices:v count:n indices:indices ranges:ranges
                   images:images waterline:line width:width height:height bounce:bounce length:bounceBytes])return 1;
        if(recorder)return [shore record:recorder directory:@(png)]?0:1;
        if(png)return [shore save:@(png)]?0:1;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        NSApp.delegate=shore;
        [NSApp run];
        return 0;
    }
}

int shore_check_shaders(const char *source) {
    @autoreleasepool {
        Shore *shore=[Shore new];
        shore.device=MTLCreateSystemDefaultDevice();
        id<MTLComputePipelineState> relief=nil, cracks=nil;
        if(!shore.device || ![shore buildPipelines:@(source) relief:&relief cracks:&cracks audit:YES])return 1;
        puts("OK,asase");
        return 0;
    }
}
