#import "shore_renderer.h"
#import "capture.h"
#import "suspension.h"
#import "shore_actions.h"
#import "metal/daylight.h"
#import "metal/ripples.h"
#import "metal/bed.h"
#import "metal/mirror.h"
#import "metal/lens.h"

enum { Concrete, Asphalt, Silt, Humus, Bark, ReliefCount };

typedef struct {
    id<MTLTexture> albedo[ReliefCount],detail[ReliefCount],zinc,plates,sprigs,danchi,cuticle,fallen;
    id<MTLTexture> bankLight,black,micro,flatMicro,cracks,powerShadow;
} ShoreMaterials;

typedef struct {
    id<MTLTexture> samples,worldZ,color,depth,road;
    id<MTLTexture> shafts,image;
    ShoreMirror reflection;
} ShoreTargets;

@interface ShoreRenderer ()
@property(nonatomic,strong,readwrite) id<MTLDevice> device;
@end

@implementation ShoreRenderer {
    id<MTLCommandQueue> _queue;
    id<MTLBuffer> _vertices,_indices;
    MetalDraws _draws;
    AquaShoreRanges _ranges;
    NSUInteger _aa,_mirrorAA;
    id<MTLTexture> _shadow, _wideSun;
    ShoreMaterials _materials;
    ShoreDaylight _daylight;
    ShoreWind _waves;
    ShoreBed _bed;
    ShoreTargets _scene;
    ShoreLens _lens;
    ShoreHistory _accepted;
    FrameFlow _flow;
    bool _traceFlow, _bankOff, _probeOff, _microOff;
    FrameStatus _status,_roadStatus;
}
- (MTLPixelFormat)colorFormat { return screen; }
- (BOOL)hasBank { return _materials.bankLight!=nil; }
- (BOOL)hasProbes { return _bed.probes!=nil; }
- (BOOL)hasMicro { return _materials.micro!=nil; }
- (BOOL)prepareBankToggle {
    if(!_materials.bankLight)return NO;
    _materials.black=[self texture:screen w:1 h:1 samples:1];
    if(!_materials.black)return NO;
    const uint32_t zero=0;
    [_materials.black replaceRegion:MTLRegionMake2D(0,0,1,1) mipmapLevel:0 withBytes:&zero bytesPerRow:4];
    return YES;
}

- (id<MTLTexture>)texture:(MTLPixelFormat)format w:(NSUInteger)w h:(NSUInteger)h samples:(NSUInteger)aa {
    MTLTextureDescriptor *t=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
    t.usage=MTLTextureUsageRenderTarget;
    if(aa>1){ t.textureType=MTLTextureType2DMultisample;t.sampleCount=aa; }
    if(aa==1 || format==hdr)t.usage|=MTLTextureUsageShaderRead;
    t.storageMode=format==screen?MTLStorageModeShared:MTLStorageModePrivate;
    return [_device newTextureWithDescriptor:t];
}
- (id<MTLTexture>)surfaceImage:(AquaPng)png mipmaps:(BOOL)mipmaps {
    NSData *data=[NSData dataWithBytesNoCopy:(void *)png.data length:png.len freeWhenDone:NO];
    NSError *error=nil;
    MTKTextureLoader *loader=[[MTKTextureLoader alloc] initWithDevice:_device];
    id<MTLTexture> src=[loader newTextureWithData:data options:@{
        MTKTextureLoaderOptionSRGB:@NO, MTKTextureLoaderOptionGenerateMipmaps:@(mipmaps)
    } error:&error];
    if(!src)NSLog(@"%@",error);
    return src;
}
- (id<MTLTexture>)surfaceImage:(AquaPng)png {
    return [self surfaceImage:png mipmaps:YES];
}
// Stack the two 2x2 pages once. All passes sample one 2x4 atlas.
- (id<MTLTexture>)leafAtlas:(const AquaShoreImages *)images {
    id<MTLTexture> near=[self surfaceImage:images->sprigs mipmaps:NO];
    id<MTLTexture> far=[self surfaceImage:images->canopy mipmaps:NO];
    if(!near || !far || near.width!=far.width || near.height!=far.height ||
       near.pixelFormat!=far.pixelFormat)return nil;
    MTLTextureDescriptor *desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:near.pixelFormat
        width:near.width height:near.height*2 mipmapped:YES];
    desc.storageMode=MTLStorageModePrivate;
    id<MTLTexture> atlas=[_device newTextureWithDescriptor:desc];
    if(!atlas)return nil;
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
    if(!blit)return nil;
    for(NSUInteger i=0;i<2;i++){
        [blit copyFromTexture:(i?far:near) sourceSlice:0 sourceLevel:0
                 sourceOrigin:MTLOriginMake(0,0,0) sourceSize:MTLSizeMake(near.width,near.height,1)
                    toTexture:atlas destinationSlice:0 destinationLevel:0
            destinationOrigin:MTLOriginMake(0,i*near.height,0)];
    }
    [blit generateMipmapsForTexture:atlas];
    [blit endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    return cmd.status==MTLCommandBufferStatusCompleted?atlas:nil;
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
    _bed.probes=[_device newTextureWithDescriptor:desc];
    if(!_bed.probes)return NO;
    [_bed.probes replaceRegion:MTLRegionMake3D(0,0,0,w,h,d) mipmapLevel:0 slice:0
                  withBytes:map.data bytesPerRow:w*4 bytesPerImage:w*h*4];
    return YES;
}
- (BOOL)uploadPowerShadow:(AquaRawMap)map {
    const NSUInteger w=1792,h=3584;
    if(!map.data || map.len!=w*h)return NO;
    MTLTextureDescriptor *desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR8Unorm
        width:w height:h mipmapped:YES];
    desc.storageMode=MTLStorageModeShared;
    _materials.powerShadow=[_device newTextureWithDescriptor:desc];
    if(!_materials.powerShadow)return NO;
    [_materials.powerShadow replaceRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0 withBytes:map.data bytesPerRow:w];
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
    if(!blit)return NO;
    [blit generateMipmapsForTexture:_materials.powerShadow];
    [blit endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    return cmd.status==MTLCommandBufferStatusCompleted;
}
- (BOOL)uploadRelief:(AquaRawMap)map {
    MTLTextureDescriptor *desc=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
        width:1 height:1 mipmapped:NO];
    desc.textureType=MTLTextureType2DArray;
    desc.arrayLength=3;
    desc.storageMode=MTLStorageModeShared;
    desc.usage=MTLTextureUsageShaderRead;
    _materials.flatMicro=[_device newTextureWithDescriptor:desc];
    if(!_materials.flatMicro)return NO;
    if(!map.len)return YES;
    const NSUInteger w=512,layer=w*w*4;
    if(!map.data || map.len!=3*layer)return NO;
    desc.width=w;desc.height=w;desc.mipmapLevelCount=10;
    _materials.micro=[_device newTextureWithDescriptor:desc];
    if(!_materials.micro)return NO;
    for(NSUInteger i=0;i<3;i++)
        [_materials.micro replaceRegion:MTLRegionMake2D(0,0,w,w) mipmapLevel:0 slice:i
                    withBytes:map.data+i*layer bytesPerRow:w*4 bytesPerImage:layer];
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
    if(!blit)return NO;
    [blit generateMipmapsForTexture:_materials.micro];
    [blit endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    return cmd.status==MTLCommandBufferStatusCompleted;
}
- (void)bindRelief:(id<MTLRenderCommandEncoder>)e {
    [e setFragmentTexture:(_materials.micro && !_microOff ? _materials.micro : _materials.flatMicro) atIndex:27];
}
// Bake once so filtering at grazing angles averages the micro-relief too.
- (BOOL)bakeSurface:(AquaPng)data index:(NSUInteger)i pipeline:(id<MTLComputePipelineState>)bake {
    id<MTLTexture> src=[self surfaceImage:data];
    if(!src)return NO;
    MTLTextureDescriptor *tile=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
        width:src.width height:src.height mipmapped:YES];
    tile.storageMode=MTLStorageModePrivate;
    tile.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _materials.albedo[i]=[_device newTextureWithDescriptor:tile];
    _materials.detail[i]=[_device newTextureWithDescriptor:tile];
    if(!_materials.albedo[i] || !_materials.detail[i])return NO;
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    id<MTLComputeCommandEncoder> e=[cmd computeCommandEncoder];
    if(!e){NSLog(@"浅瀬 初期化失敗 [relief]");return NO;}
    [e setComputePipelineState:bake];
    const uint32_t bark=i==Bark;
    [e setBytes:&bark length:sizeof(bark) atIndex:0];
    [e setTexture:src atIndex:0];
    [e setTexture:_materials.albedo[i] atIndex:1];
    [e setTexture:_materials.detail[i] atIndex:2];
    [e dispatchThreadgroups:MTLSizeMake((tile.width+7)/8,(tile.height+7)/8,1)
       threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [e endEncoding];
    id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
    if(!blit){NSLog(@"浅瀬 初期化失敗 [relief mipmaps]");return NO;}
    [blit generateMipmapsForTexture:_materials.albedo[i]];
    [blit generateMipmapsForTexture:_materials.detail[i]];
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
    _materials.cracks=[_device newTextureWithDescriptor:map];
    if(!_materials.cracks)return NO;
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    id<MTLComputeCommandEncoder> e=[cmd computeCommandEncoder];
    if(!e)return NO;
    [e setComputePipelineState:bake];
    [e setTexture:_materials.cracks atIndex:0];
    [e dispatchThreadgroups:MTLSizeMake(map.width/8,map.height/8,1) threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [e endEncoding];
    [cmd commit];
    [cmd waitUntilCompleted];
    if(cmd.status!=MTLCommandBufferStatusCompleted){NSLog(@"%@",cmd.error);return NO;}
    return YES;
}
- (BOOL)buildPipelines:(NSString *)source relief:(id<MTLComputePipelineState> *)relief
                cracks:(id<MTLComputePipelineState> *)cracks audit:(BOOL)audit {
    _traceFlow=traceFrames();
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
    if(!(_waves.prepare=kernel(@"prepareWind")))return NO;
    if(!(_waves.waves=kernel(@"waveField")))return NO;
    if(!(_waves.breeze=kernel(@"plantWind")))return NO;
    if(!(_daylight.makeNoise=kernel(@"makeCloudNoise")))return NO;
    if(!(_daylight.makeDome=kernel(@"makeDome")))return NO;
    if(!(_lens.extractSun=kernel(@"extractSun")))return NO;
    if(!(_lens.adapt=kernel(@"adaptEye")))return NO;
    for(DrawPass pass=PassSun;pass<=PassDevelop;pass++)
        if(!makeMetalDraw(&_draws,lib,pass,_aa,_mirrorAA,audit))return NO;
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
    if(bounce || bounceBytes){
        const BOOL study=bounceBytes==4*768*640;
        const NSUInteger w=study?768:1024,h=study?640:2688;
        if(!bounce || bounceBytes!=4*w*h)return NO;
        MTLTextureDescriptor *map=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                                                      width:w height:h mipmapped:NO];
        map.usage=MTLTextureUsageShaderRead;
        map.storageMode=MTLStorageModeShared;
        _materials.bankLight=[_device newTextureWithDescriptor:map];
        if(![self prepareBankToggle])return NO;
        [_materials.bankLight replaceRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0 withBytes:bounce bytesPerRow:4*w];
    }
    _ranges=*ranges;
    _vertices=[_device newBufferWithBytes:v length:n*sizeof(*v) options:MTLResourceStorageModeShared];
    _indices=[_device newBufferWithBytes:indices length:_ranges.end*sizeof(*indices) options:MTLResourceStorageModeShared];
    _shadow=[self texture:depth w:2048 h:2048 samples:1];
    // 12.5 mm samples over the 16 x 40 m fixed projection.
    _wideSun=[self texture:depth w:1280 h:3200 samples:1];
    if(!_wideSun)return NO;
    // One small sun-space tile per swimmer, independent of camera zoom.
    _bed.membranes=[self texture:metalFormat(TargetMembranes) w:384*AquaSwimWakes h:384 samples:1];
    _accepted=emptyShoreHistory();
    _bed.prints=[self texture:metalFormat(TargetTracks) w:AquaTrackTile*AquaTrackColumns
                        h:AquaTrackTile*(AquaCrawlers/AquaTrackColumns) samples:1];
    if(!_bed.membranes || !_bed.prints)return NO;
    id<MTLComputePipelineState> bake=nil, cracks=nil;
    if(![self buildPipelines:source relief:&bake cracks:&cracks audit:NO])return NO;
    _materials.zinc=[self surfaceImage:images->zinc];
    _materials.plates=[self surfaceImage:images->plates];
    _materials.sprigs=[self leafAtlas:images];
    _materials.danchi=[self surfaceImage:images->danchi];
    _materials.cuticle=[self surfaceImage:images->cuticle];
    _materials.fallen=[self surfaceImage:images->fallen];
    if(![self uploadPowerShadow:images->powerShadow])return NO;
    if(![self uploadProbes:images->probes] || ![self uploadRelief:images->relief])return NO;
    if(!_materials.zinc || !_materials.plates || !_materials.sprigs || !_materials.danchi || !_materials.cuticle || !_materials.fallen ||
       ![self bakeSurface:images->concrete index:Concrete pipeline:bake] ||
       ![self bakeSurface:images->asphalt index:Asphalt pipeline:bake] ||
       ![self bakeSurface:images->silt index:Silt pipeline:bake] ||
       ![self bakeSurface:images->bark index:Bark pipeline:bake] ||
       ![self bakeSurface:images->humus index:Humus pipeline:bake] ||
       ![self bakeCracks:cracks])return NO;
    if(!makeWind(&_waves,_device,line,width,height))return NO;
    if(!makeBloom(&_lens,_device))return NO;
    if(!makeDaylight(&_daylight,_device))return NO;
    return _vertices && _indices && _shadow;
}

- (void)discardTargets {
    // ARC releases this size as a unit. Submitted command buffers still
    // retain everything they use, including transient contact uploads.
    _scene=(ShoreTargets){0};
    discardRoad(&_accepted);
}

- (BOOL)makeTargets:(NSUInteger)w height:(NSUInteger)h {
    if(!makeMirror(&_scene.reflection,_device,_mirrorAA,w,h,&_status))return NO;
    _scene.worldZ=FRAME_STAGE(_status,"worldZ",[self texture:depth w:w h:h samples:_aa]);
    if(!_scene.worldZ)return NO;
    _scene.depth=FRAME_STAGE(_status,"sceneZ",[self texture:depth w:w h:h samples:1]);
    if(!_scene.depth)return NO;
    _scene.shafts=FRAME_STAGE(_status,"shafts",[self texture:metalFormat(TargetShafts) w:(w+2)/3 h:(h+2)/3 samples:1]);
    if(!_scene.shafts)return NO;
    _scene.samples=FRAME_STAGE(_status,"samples",[self texture:hdr w:w h:h samples:_aa]);
    if(!_scene.samples)return NO;
    _scene.color=FRAME_STAGE(_status,"world",[self texture:hdr w:w h:h samples:1]);
    return _scene.color!=nil;
}

- (BOOL)sizeFor:(id<MTLTexture>)color {
    NSUInteger w=color.width,h=color.height;
    _status.stage="target";
    if(!w || !h)return NO;
    if(_scene.color.width==w && _scene.color.height==h)return YES;
    // Release the old size first to avoid retaining two full sets on resize.
    // Never leave a partial set visible, even if the window goes back to its old size.
    [self discardTargets];
    if([self makeTargets:w height:h])return YES;
    [self discardTargets];
    return NO;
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
- (BOOL)bakeRoad:(id<MTLCommandBuffer>)cmd frame:(const AquaFrame *)f model:(const AquaModelDraw *)model {
    // The cache is optional. Draw the live road on failure, and try again
    // next frame without counting an unsubmitted bake as ready.
    if(!_scene.road)_scene.road=FRAME_STAGE(_roadStatus,"road",[self texture:hdr w:_scene.color.width h:_scene.color.height samples:_aa]);
    if(!_scene.road){frameResult(&_roadStatus,@"浅瀬 路面",_scene.color,NO);return NO;}
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=_scene.road;
    pass.colorAttachments[0].loadAction=MTLLoadActionDontCare;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    pass.depthAttachment.texture=_scene.worldZ;
    pass.depthAttachment.loadAction=MTLLoadActionClear;
    pass.depthAttachment.clearDepth=drawClearDepth(TargetRoad);
    pass.depthAttachment.storeAction=MTLStoreActionDontCare;
    id<MTLRenderCommandEncoder> e=FRAME_STAGE(_roadStatus,frameAccess[StepBake].label,[cmd renderCommandEncoderWithDescriptor:pass]);
    frameResult(&_roadStatus,@"浅瀬 路面",_scene.color,e!=nil);
    if(!e)return NO;
    noteStep(&_flow,StepBake);
    bindMetalDraw(&_draws,e,PassBakeRoad);
    [self bindRelief:e];
    [e setFragmentTexture:_materials.cracks atIndex:24];
    [e setVertexTexture:_waves.plants atIndex:0];
    [e setVertexBuffer:_vertices offset:0 atIndex:0];
    [e setVertexBytes:f length:sizeof(*f) atIndex:1];
    [e setVertexBytes:model->poses length:sizeof(model->poses) atIndex:2];
    [e setFragmentBytes:f length:sizeof(*f) atIndex:1];
    [e setFragmentTexture:_materials.albedo[Asphalt] atIndex:8];
    [e setFragmentTexture:_materials.detail[Asphalt] atIndex:9];
    [e setFragmentTexture:_materials.albedo[Silt] atIndex:10];
    [e setFragmentTexture:_materials.detail[Silt] atIndex:11];
    [e setFragmentTexture:_materials.albedo[Humus] atIndex:12];
    [e setFragmentTexture:_materials.detail[Humus] atIndex:13];
    BOOL drawn=[self draw:e from:_ranges.pavementStart to:_ranges.detailsStart view:AquaViewWorld frame:f];
    [e endEncoding];
    return drawn;
}

- (BOOL)drawMembranes:(id<MTLCommandBuffer>)cmd packet:(const AquaShoreDraw *)draw {
    const AquaFrame *frame=&draw->model.frame;
    MTLRenderPassDescriptor *film=[MTLRenderPassDescriptor renderPassDescriptor];
    film.colorAttachments[0].texture=_bed.membranes;
    film.colorAttachments[0].loadAction=MTLLoadActionClear;
    film.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> lobes=FRAME_STAGE(_status,frameAccess[StepMembranes].label,[cmd renderCommandEncoderWithDescriptor:film]);
    if(!lobes)return NO;
    noteStep(&_flow,StepMembranes);
    bindMetalDraw(&_draws,lobes,PassMembranes);
    [lobes setVertexBuffer:_vertices offset:0 atIndex:0];
    [lobes setVertexBytes:frame length:sizeof(*frame) atIndex:1];
    [lobes setVertexBytes:draw->model.poses length:sizeof(draw->model.poses) atIndex:2];
    [self mesh:lobes from:_ranges.translucentStart to:_ranges.end];
    [lobes endEncoding];
    return YES;
}

- (void)bindScene:(id<MTLRenderCommandEncoder>)e packet:(const AquaShoreDraw *)draw
          history:(const ShoreHistory *)next mirror:(BOOL)mirror {
    const AquaFrame *frame=&draw->model.frame;
    [e setFragmentTexture:_materials.albedo[Bark] atIndex:16];
    [e setFragmentTexture:_materials.detail[Bark] atIndex:17];
    [e setFragmentTexture:_materials.cuticle atIndex:18];
    [e setFragmentTexture:_materials.fallen atIndex:23];
    [self bindRelief:e];
    if(_bed.probes){
        const uint32_t enabled=!_probeOff;
        [e setFragmentTexture:_bed.probes atIndex:26];
        [e setFragmentBytes:&enabled length:sizeof(enabled) atIndex:8];
    }
    if(_materials.bankLight)[e setFragmentTexture:(_bankOff?_materials.black:_materials.bankLight) atIndex:25];
    [e setFragmentTexture:_waves.beams atIndex:14];
    [e setFragmentTexture:_shadow atIndex:0];
    [e setFragmentTexture:_wideSun atIndex:28];
    [e setFragmentTexture:_bed.membranes atIndex:21];
    [e setFragmentTexture:_bed.prints atIndex:22];
    [e setFragmentBytes:next->patches length:sizeof(next->patches) atIndex:3];
    const uint32_t reflection=mirror;
    [e setFragmentBytes:&reflection length:sizeof(reflection) atIndex:4];
    [e setFragmentBytes:draw->model.poses+AquaSwimWakes length:AquaCrawlers*sizeof(AquaPose) atIndex:6];
    [e setFragmentBytes:draw->model.plates.frames length:sizeof(draw->model.plates.frames) atIndex:7];
    [e setFragmentBytes:draw->shadows length:sizeof(draw->shadows) atIndex:2];
    [e setFragmentTexture:_materials.danchi atIndex:1];
    [e setFragmentTexture:_materials.albedo[Concrete] atIndex:4];
    [e setFragmentTexture:_materials.detail[Concrete] atIndex:5];
    [e setFragmentTexture:_materials.zinc atIndex:6];
    [e setFragmentTexture:_materials.plates atIndex:7];
    [e setFragmentTexture:_materials.albedo[Asphalt] atIndex:8];
    [e setFragmentTexture:_materials.detail[Asphalt] atIndex:9];
    [e setFragmentTexture:_materials.albedo[Silt] atIndex:10];
    [e setFragmentTexture:_materials.detail[Silt] atIndex:11];
    [e setFragmentTexture:_materials.albedo[Humus] atIndex:12];
    [e setFragmentTexture:_materials.detail[Humus] atIndex:13];
    bindSky(&_daylight,e,next->skyEpoch);
    [e setFragmentBytes:frame length:sizeof(*frame) atIndex:1];
}

// Metal shares one geometry path across shadow, mirror and street. Keep
// the multisample resolves in the attachment store actions of these passes.
// Render only scenery, using the same wind field and leaf coverage as
// near the eye. Do not let the camera's visibility list trim this view.
- (BOOL)wideSun:(id<MTLCommandBuffer>)cmd packet:(const AquaShoreDraw *)draw {
    MTLRenderPassDescriptor *p=[MTLRenderPassDescriptor renderPassDescriptor];
    p.depthAttachment.texture=_wideSun;
    p.depthAttachment.loadAction=MTLLoadActionClear;
    p.depthAttachment.clearDepth=drawClearDepth(TargetShadow);
    p.depthAttachment.storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> e=FRAME_STAGE(_status,"street sun",[cmd renderCommandEncoderWithDescriptor:p]);
    if(!e)return NO;
    [e setVertexTexture:_waves.plants atIndex:0];
    [e setVertexBuffer:_vertices offset:0 atIndex:0];
    [e setVertexBytes:&draw->model.frame length:sizeof(AquaFrame) atIndex:1];
    [e setVertexBytes:draw->model.poses length:sizeof(draw->model.poses) atIndex:2];
    bindMetalDraw(&_draws,e,PassWideSun);
    [self mesh:e from:0 to:_ranges.foliageStart];
    bindMetalDraw(&_draws,e,PassWideLeaf);
    [e setFragmentTexture:_materials.sprigs atIndex:1];
    [self mesh:e from:_ranges.foliageStart to:_ranges.pavementStart];
    [e endEncoding];
    return YES;
}

- (BOOL)drawPass:(ShorePass)pass command:(id<MTLCommandBuffer>)cmd packet:(const AquaShoreDraw *)draw
         history:(const ShoreHistory *)next cached:(BOOL)cached {
    const AquaFrame *frame=&draw->model.frame;
    const BOOL shadow=pass.view==AquaViewShadow, mirror=pass.view==AquaViewMirror;
    const BOOL world=pass.view==AquaViewWorld;
    MTLRenderPassDescriptor *p=[MTLRenderPassDescriptor renderPassDescriptor];
    p.depthAttachment.texture=shadow?_shadow:mirror?_scene.reflection.depth:_scene.worldZ;
    p.depthAttachment.loadAction=MTLLoadActionClear;
    p.depthAttachment.clearDepth=drawClearDepth(drawRules[pass.solid].target);
    p.depthAttachment.storeAction=shadow?MTLStoreActionStore:MTLStoreActionDontCare;
    if(!shadow){
        p.colorAttachments[0].texture=mirror?_scene.reflection.samples:_scene.samples;
        p.colorAttachments[0].loadAction=MTLLoadActionClear;
        p.colorAttachments[0].clearColor=mirror?MTLClearColorMake(0.,0.,0.,0.):MTLClearColorMake(0.61,0.8,1.,-9.);
        p.colorAttachments[0].resolveTexture=mirror?_scene.reflection.color:_scene.color;
        p.colorAttachments[0].storeAction=MTLStoreActionMultisampleResolve;
        if(world){
            p.depthAttachment.resolveTexture=_scene.depth;
            p.depthAttachment.depthResolveFilter=MTLMultisampleDepthResolveFilterMax;
            p.depthAttachment.storeAction=MTLStoreActionMultisampleResolve;
        }
    }
    noteStep(&_flow,pass.step);
    id<MTLRenderCommandEncoder> e=FRAME_STAGE(_status,frameAccess[pass.step].label,[cmd renderCommandEncoderWithDescriptor:p]);
    if(!e)return NO;
    [e setVertexTexture:_waves.plants atIndex:0];
    [e setVertexBuffer:_vertices offset:0 atIndex:0];
    [e setVertexBytes:frame length:sizeof(*frame) atIndex:1];
    [e setVertexBytes:draw->model.poses length:sizeof(draw->model.poses) atIndex:2];
    if(!mirror){
        [e setVertexBytes:&draw->model.feet length:sizeof(draw->model.feet) atIndex:4];
        [e setVertexBytes:&draw->model.plates length:sizeof(draw->model.plates) atIndex:5];
    }
    if(!shadow){
        [self bindScene:e packet:draw history:next mirror:mirror];
        if(world){
            bindMetalDraw(&_draws,e,PassSky);
            [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        }
    }
    bindMetalDraw(&_draws,e,pass.solid);
    // The substrate receives shadows. Only scenery above water reflects.
    if(![self draw:e from:0 to:_ranges.foliageStart view:pass.view frame:frame]){[e endEncoding];return NO;}
    if(shadow && ![self draw:e from:_ranges.detailsStart to:_ranges.end view:pass.view frame:frame]){[e endEncoding];return NO;}
    if(world){
        noteStep(&_flow,cached?StepCached:StepLive);
        bindMetalDraw(&_draws,e,cached?PassLitRoad:PassLiveRoad);
        [e setFragmentTexture:_materials.powerShadow atIndex:29];
        if(cached)[e setFragmentTexture:_scene.road atIndex:19];
        else [e setFragmentTexture:_materials.cracks atIndex:24];
        if(![self draw:e from:_ranges.pavementStart to:_ranges.detailsStart view:pass.view frame:frame]){[e endEncoding];return NO;}
        noteStep(&_flow,StepDetail);
        bindMetalDraw(&_draws,e,pass.solid);
        if(![self draw:e from:_ranges.detailsStart to:_ranges.translucentStart view:pass.view frame:frame]){[e endEncoding];return NO;}
    }
    // Keep alpha testing out of the opaque scene, including the depth-only pass.
    bindMetalDraw(&_draws,e,pass.leaves);
    [e setFragmentTexture:_materials.sprigs atIndex:1];
    if(![self draw:e from:_ranges.foliageStart to:_ranges.pavementStart view:pass.view frame:frame]){[e endEncoding];return NO;}
    if(world){
        // Behind the transparent lobes. Reuse world depth, lighting
        // and refraction, leaving physical height and depth untouched.
        size_t count=draw->plumeCount;
        if(count){
            bindMetalDraw(&_draws,e,PassSediment);
            [e setFragmentTexture:_daylight.noise atIndex:20];
            [e setVertexBytes:draw->plumes length:count*sizeof(AquaPlume) atIndex:3];
            [e drawPrimitives:MTLPrimitiveTypeTriangleStrip vertexStart:0 vertexCount:4
                instanceCount:count*4*AquaMotesPerSite];
        }
        bindMetalDraw(&_draws,e,PassWings);
        if(![self draw:e from:_ranges.translucentStart to:_ranges.end view:pass.view frame:frame]){[e endEncoding];return NO;}
    }
    [e endEncoding];
    return YES;
}

- (BOOL)lightShafts:(id<MTLCommandBuffer>)cmd frame:(const AquaFrame *)frame epoch:(int)epoch {
    MTLRenderPassDescriptor *air=[MTLRenderPassDescriptor renderPassDescriptor];
    air.colorAttachments[0].texture=_scene.shafts;
    air.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> scatter=FRAME_STAGE(_status,frameAccess[StepAir].label,[cmd renderCommandEncoderWithDescriptor:air]);
    if(!scatter)return NO;
    noteStep(&_flow,StepAir);
    bindMetalDraw(&_draws,scatter,PassShafts);
    [scatter setFragmentBytes:frame length:sizeof(*frame) atIndex:1];
    [scatter setFragmentTexture:_wideSun atIndex:28];
    [scatter setFragmentTexture:_scene.depth atIndex:1];
    bindSky(&_daylight,scatter,epoch);
    [scatter drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [scatter endEncoding];
    return YES;
}

- (BOOL)compositeWater:(id<MTLCommandBuffer>)cmd color:(id<MTLTexture>)color
                packet:(const AquaShoreDraw *)draw epoch:(int)epoch {
    const AquaFrame *frame=&draw->model.frame;
    _flow.lens=shore_effect_enabled(_state,ShoreDepthOfField);
    BOOL dof=_flow.lens;
    if(dof && !_scene.image){
        _scene.image=FRAME_STAGE(_status,"lensImage",[self texture:hdr w:color.width h:color.height samples:1]);
        if(!_scene.image)return NO;
    }
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.colorAttachments[0].texture=dof?_scene.image:color;
    pass.colorAttachments[0].storeAction=MTLStoreActionStore;
    id<MTLRenderCommandEncoder> e=FRAME_STAGE(_status,frameAccess[StepWater].label,[cmd renderCommandEncoderWithDescriptor:pass]);
    if(!e)return NO;
    bindSky(&_daylight,e,epoch);
    noteStep(&_flow,dof?StepWaterLens:StepWater);
    bindMetalDraw(&_draws,e,dof?PassWaterLens:PassWater);
    if(dof){
        [e setFragmentBuffer:_lens.focus offset:0 atIndex:6];
    }else{
        const float off=0.f;
        [e setFragmentBytes:&off length:sizeof(off) atIndex:6];
    }
    float focusMix=shore_focus_mix(_state);
    [e setFragmentBytes:&focusMix length:sizeof(focusMix) atIndex:5];
    _flow.adaptation=shore_effect_enabled(_state,ShoreAdaptation);
    if(_flow.adaptation){
        [e setFragmentBuffer:_lens.exposure offset:0 atIndex:4];
    }else{
        const float neutral[]={0.f,1.f};
        [e setFragmentBytes:neutral length:sizeof(neutral) atIndex:4];
    }
    [e setFragmentBytes:draw->wakes length:sizeof(draw->wakes) atIndex:3];
    [e setFragmentBytes:&draw->waves length:sizeof(draw->waves) atIndex:2];
    [e setFragmentBytes:frame length:sizeof(*frame) atIndex:1];
    [e setFragmentBuffer:_waves.packets offset:0 atIndex:7];
    [e setFragmentTexture:_waves.slope atIndex:7];
    [e setFragmentTexture:_waves.coast atIndex:8];
    [e setFragmentTexture:_shadow atIndex:9];
    [e setFragmentTexture:_wideSun atIndex:28];
    AquaSiltCloud mud={0};
    AquaFloat4 shape[AquaSiltLobes]={0};
    packSuspension(draw,&mud,shape);
    [e setFragmentBytes:&mud length:sizeof(mud) atIndex:8];
    [e setFragmentBytes:shape length:sizeof(shape) atIndex:9];
    [e setFragmentBytes:draw->shadows length:sizeof(draw->shadows) atIndex:10];
    [e setFragmentTexture:_daylight.noise atIndex:10];
    [e setFragmentTexture:_bed.membranes atIndex:11];
    [e setFragmentTexture:_scene.color atIndex:0];
    [e setFragmentTexture:_scene.reflection.color atIndex:1];
    [e setFragmentTexture:_scene.shafts atIndex:4];
    [e setFragmentTexture:_scene.depth atIndex:5];
    [e setFragmentTexture:_lens.bloom atIndex:6];
    [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [e endEncoding];
    if(dof){
        pass.colorAttachments[0].texture=color;
        id<MTLRenderCommandEncoder> lensPass=FRAME_STAGE(_status,frameAccess[StepDevelop].label,[cmd renderCommandEncoderWithDescriptor:pass]);
        if(!lensPass)return NO;
        noteStep(&_flow,StepDevelop);
        bindMetalDraw(&_draws,lensPass,PassDevelop);
        [lensPass setFragmentBytes:frame length:sizeof(*frame) atIndex:1];
        [lensPass setFragmentTexture:_scene.image atIndex:0];
        [lensPass drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
        [lensPass endEncoding];
    }
    return YES;
}

- (id<MTLCommandBuffer>)render:(id<MTLTexture>)color delta:(float)dt capture:(AquaFrame *)out cached:(bool *)reuse {
    if(![self sizeFor:color]){
        frameResult(&_status,@"浅瀬",color,NO);
        return nil;
    }
    ShoreHistory next=_accepted;
    _flow=(FrameFlow){.validCache=validShoreCache(&_accepted,_scene.road!=nil)};
    id<MTLCommandBuffer> cmd=[self encode:color delta:dt capture:out cached:reuse cache:&next];
    if(cmd && !finishFlow(&_flow,_traceFlow)){
        _status.stage="frame dependencies";
        cmd=nil;
    }
    frameResult(&_status,@"浅瀬",color,cmd!=nil);
    // All callers immediately submit a non-nil buffer on this queue.
    if(cmd){
        _accepted=next;
        shore_accept_view(_state);
    }
    return cmd;
}

- (id<MTLCommandBuffer>)encode:(id<MTLTexture>)color delta:(float)dt capture:(AquaFrame *)out
                       cached:(bool *)reuse cache:(ShoreHistory *)next {
    id<MTLCommandBuffer> cmd=FRAME_STAGE(_status,"command",[_queue commandBuffer]);
    if(!cmd)return nil;
    AquaShoreDraw draw;
    _status.stage="shore_tick";
    if(!shore_tick(_state,dt,(float)color.width/color.height,&draw,sizeof(draw))
       || draw.plumeCount>AquaSiltCapacity)return nil;
    _bankOff=!shore_effect_enabled(_state,ShoreBounce);
    _probeOff=!shore_effect_enabled(_state,ShoreProbes);
    _microOff=!shore_effect_enabled(_state,ShoreMicro);
    // Keep the recorded camera unsnapped. All GPU passes borrow this packet.
    AquaFrame *frame=&draw.model.frame;
    if(out)*out=*frame;
    float pitch=2.f*frame->lightRight[3]/_shadow.width;
    frame->lightRight[0]=roundf(frame->lightRight[0]/pitch)*pitch;
    frame->lightRight[2]=roundf(frame->lightRight[2]/pitch)*pitch;
    ShoreEncoding ctx={cmd,&_flow,&_status};
    if(!trackSand(ctx,&_bed,&_draws,_state,frame->eyeTime[3],next))return nil;
    if(!updateSky(ctx,&_daylight,frame,next))return nil;
    float coverage=fminf(1.f,fmaxf(0.f,(-frame->forward[1]-.18f)/.11f));
    frame->focus[3]=coverage*coverage*(3.f-2.f*coverage);
    if(!updateWind(ctx,&_waves,&draw))return nil;

    RoadAction road=planRoad(next,frame,_microOff,true);
    BOOL cached=road==RoadReuse;
    if(cached)_flow.imported|=ImgRoad;
    if(reuse)*reuse=cached;
    if(road==RoadBake && [self bakeRoad:cmd frame:frame model:&draw.model]){
        roadBaked(next);
        cached=YES;
    }
    if(![self drawMembranes:cmd packet:&draw])return nil;
    if(updateStreetSun(next,frame) && ![self wideSun:cmd packet:&draw])return nil;
    for(size_t i=0;i<sizeof(scenePasses)/sizeof(scenePasses[0]);i++){
        if(![self drawPass:scenePasses[i] command:cmd packet:&draw history:next cached:cached])return nil;
    }
    noteStep(&_flow,StepResolve);
    if(!finishMirror(ctx,&_scene.reflection))return nil;

    if(![self lightShafts:cmd frame:frame epoch:next->skyEpoch])return nil;
    MeterInputs inputs={_scene.color,_scene.depth,_scene.reflection.color};
    if(!meterEye(ctx,&_lens,frame,inputs,planMeter(next,dt),shore_focus_distance(_state)))return nil;
    if(!extractSun(ctx,&_lens,frame,_scene.color))return nil;
    if(![self compositeWater:cmd color:color packet:&draw epoch:next->skyEpoch])return nil;
    return cmd;
}

- (BOOL)record:(void *)recorder directory:(NSString *)dir {
    _traceFlow=capture_pass_trace(recorder);
    id<MTLTexture> target=[self texture:screen w:2304 h:1296 samples:1];
    NSLog(@"Shore Metal allocated %llu bytes, bank %llu bytes",
          (unsigned long long)_device.currentAllocatedSize,(unsigned long long)_materials.bankLight.allocatedSize);
    return captureFrames(recorder,_state,dir,target,_aa,_mirrorAA,
        ^id<MTLCommandBuffer>(float dt,AquaFrame *frame,bool *cached){
            return [self render:target delta:dt capture:frame cached:cached];
        });
}
- (BOOL)checkLifetimes {
    __block id<MTLBuffer> exposure=nil,focus=nil;
    return checkMetalLifetimes(^id<MTLCommandBuffer>(SizeTrial trial,unsigned i,unsigned frame){
        NSUInteger w=trial.w,h=trial.h;
        id<MTLTexture> dst=[self texture:screen w:w h:h samples:1];
        id<MTLCommandBuffer> cmd=[self render:dst delta:0 capture:NULL cached:NULL];
        if(!cmd || !checkImports(trial,i,frame,&self->_flow))return nil;
        if(!frame){exposure=self->_lens.exposure;focus=self->_lens.focus;}
        if(!exposure || !focus || exposure!=self->_lens.exposure || focus!=self->_lens.focus)return nil;
        const ShoreTargets *s=&self->_scene;
        if(s->color.width!=w || s->depth.height!=h || s->reflection.color.width!=(w+1)/2 ||
           s->shafts.height!=(h+2)/3 || (!i && s->road))return nil;
        return cmd;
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
- (void)present:(id<CAMetalDrawable>)drawable delta:(float)dt {
    id<MTLCommandBuffer> cmd=[self render:drawable.texture delta:dt capture:NULL cached:NULL];
    if(!cmd)return;
    __weak ShoreRenderer *owner=self;
    [cmd addCompletedHandler:^(id<MTLCommandBuffer> done){
        if(done.status!=MTLCommandBufferStatusError)return;
        NSLog(@"浅瀬 GPU 描画失敗 %@",done.error);
        // The GPU may have written only part of a shared texture.
        dispatch_async(dispatch_get_main_queue(),^{
            ShoreRenderer *renderer=owner;
            if(renderer)renderer->_accepted=emptyShoreHistory();
        });
    }];
    [cmd presentDrawable:drawable];[cmd commit];
}
@end

int shore_check_shaders(const char *source) {
    @autoreleasepool {
        ShoreRenderer *shore=[ShoreRenderer new];
        shore.device=MTLCreateSystemDefaultDevice();
        id<MTLComputePipelineState> relief=nil, cracks=nil;
        if(!shore.device || ![shore buildPipelines:@(source) relief:&relief cracks:&cracks audit:YES])return 1;
        puts("OK,asase");
        return 0;
    }
}
