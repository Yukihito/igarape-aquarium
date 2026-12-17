#import <AppKit/AppKit.h>
#import <MetalKit/MetalKit.h>
#import <QuartzCore/QuartzCore.h>
#import "scene.h"
#include <sys/sysctl.h>

static const MTLPixelFormat colorFormat = MTLPixelFormatBGRA8Unorm;
static const MTLPixelFormat depthFormat = MTLPixelFormatDepth32Float;
static void report(NSString *message) { fprintf(stderr, "Igarapé: %s\n",message.UTF8String); }

typedef NS_ENUM(NSUInteger, BlendMode) { Replace, SourceOver, Transmit, Scatter };

@interface Renderer : NSObject
@property(readonly) id<MTLDevice> device;
@property(readonly) NSUInteger samples;
@property(readonly) BOOL lightweight;
@property(nonatomic) BOOL ssaoEnabled;
- (instancetype)initWithScene:(const AquaScene *)scene samples:(NSUInteger)samples lightweight:(BOOL)lightweight;
- (id<MTLCommandBuffer>)encode:(id<MTLTexture>)output delta:(double)dt;
- (BOOL)snapshot:(NSString *)path benchmark:(AquaBenchmark *)benchmark;
@end

@implementation Renderer {
    const AquaScene *_scene;
    id<MTLBuffer> _poses, _rigs;
    id<MTLCommandQueue> _queue;
    id<MTLBuffer> _vertices, _indices;
    id<MTLRenderPipelineState> _world, _sky, _depthOnly, _motes, _bubbles, _transmit, _scatter;
    id<MTLDepthStencilState> _depthWrite, _depthRead, _depthAlways;
    id<MTLRenderPipelineState> _shellDepthOnly, _layeredShell, _shell, _copyScene, _focusBackground;
    id<MTLComputePipelineState> _gatherDepths, _ssao, _filterAO, _lightShafts;
    id<MTLComputePipelineState> _classifyShadows, _resolvePenumbra;
    id<MTLTexture> _bedDepth, _shadowBands, _penumbra;
    AquaFloat4 _bedLight;
    id<MTLTexture> _volume, _canopy;
    id<MTLRenderPipelineState> _reflection;
    id<MTLTexture> _mirror, _mirrorDepth, _glass, _glassDepth;
    id<MTLRenderPipelineState> _occludedWorld, _blendedWorld, _occludedBlendedWorld;
    id<MTLTexture> _aoDepth, _aoPairs, _aoRaw, _aoMap;
    id<MTLTexture> _focusColor, _focusDepth;
    id<MTLRenderPipelineState> _present, _exterior;
    id<MTLComputePipelineState> _extractLight, _spreadLight;
    id<MTLTexture> _highlights, _bloom, _glow;
    id<MTLComputePipelineState> _gatherForeground, _softenForeground;
    id<MTLTexture> _foreground, _foregroundTemp;
    id<MTLTexture> _pigment, _shadow, _shellDepth, _backdrop, _multisampleColor, _sceneDepth, _opaqueDepth;
}
- (id<MTLRenderPipelineState>)pipeline:(id<MTLLibrary>)lib vertex:(NSString *)v fragment:(NSString *)f blend:(BlendMode)blend {
    return [self pipeline:lib vertex:v fragment:f blend:blend samples:_samples depth:depthFormat];
}
- (id<MTLRenderPipelineState>)pipeline:(id<MTLLibrary>)lib vertex:(NSString *)v fragment:(NSString *)f blend:(BlendMode)blend samples:(NSUInteger)samples depth:(MTLPixelFormat)depth {
    MTLRenderPipelineDescriptor *d=[MTLRenderPipelineDescriptor new];
    d.label=v;
    d.vertexFunction=[lib newFunctionWithName:v];
    d.depthAttachmentPixelFormat=depth;
    if(f){
        d.rasterSampleCount=samples;
        d.fragmentFunction=[lib newFunctionWithName:f];
        MTLRenderPipelineColorAttachmentDescriptor *a=d.colorAttachments[0];
        a.pixelFormat=colorFormat;
        a.blendingEnabled=blend!=Replace;
        a.sourceRGBBlendFactor=MTLBlendFactorSourceAlpha;
        a.destinationRGBBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
        a.sourceAlphaBlendFactor=MTLBlendFactorOne;
        a.destinationAlphaBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
        if(blend==Transmit || blend==Scatter) {
            // For distant details the otherwise opaque alpha carries a blur
            // limit. Keep depth read-only through both transparent passes.
            if(blend==Scatter) a.alphaBlendOperation=MTLBlendOperationMin;
            else a.writeMask=MTLColorWriteMaskRed | MTLColorWriteMaskGreen | MTLColorWriteMaskBlue;
            a.sourceRGBBlendFactor=blend==Transmit ? MTLBlendFactorZero : MTLBlendFactorOne;
            a.destinationRGBBlendFactor=blend==Transmit ? MTLBlendFactorSourceColor : MTLBlendFactorOneMinusSourceColor;
        }
    }
    NSError *error=nil;
    id<MTLRenderPipelineState> p=[_device newRenderPipelineStateWithDescriptor:d error:&error];
    if(!p)report(error.localizedDescription ?: @"Failed to create render pipeline");
    return p;
}
- (id<MTLTexture>)pigmentMap:(const AquaScene *)scene {
    NSUInteger w=scene->pigmentWidth, h=scene->pigmentHeight;
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRG8Unorm
                                                                                width:w height:h mipmapped:YES];
    d.textureType=MTLTextureType2DArray;
    d.arrayLength=scene->pigmentLayers;
    d.usage=MTLTextureUsageShaderRead;
    id<MTLTexture> texture=[_device newTextureWithDescriptor:d];
    if(!texture)return nil;
    NSUInteger rowBytes=2*w;
    for(NSUInteger animal=0;animal<d.arrayLength;animal++) {
        [texture replaceRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0 slice:animal
                     withBytes:scene->pigment+animal*rowBytes*h bytesPerRow:rowBytes bytesPerImage:rowBytes*h];
    }
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
    if(!blit)return nil;
    [blit generateMipmapsForTexture:texture];
    [blit endEncoding];
    [cmd commit];[cmd waitUntilCompleted];
    return cmd.status==MTLCommandBufferStatusCompleted ? texture : nil;
}
- (instancetype)initWithScene:(const AquaScene *)scene samples:(NSUInteger)samples lightweight:(BOOL)lightweight {
    if(!(self=[super init]))return nil;
    _scene=scene;
    if(!scene->sandEnd || scene->sandEnd>=scene->opaqueEnd || scene->opaqueEnd%3 ||
       scene->opaqueEnd>scene->shellStart || scene->shellStart>scene->translucentStart ||
       scene->translucentStart>scene->tetraTailEnd || scene->tetraTailEnd>scene->reflectionStart ||
       scene->reflectionStart>scene->outerStart || scene->outerStart>scene->indexCount) {
        report(@"不透明部分の描画範囲が不正です。");return nil;
    }
    _device=MTLCreateSystemDefaultDevice();
    if(!_device){report(@"Metal GPU が見つかりません。");return nil;}
    _lightweight=lightweight;
    _samples=lightweight ? 2 : (samples ?: ([_device supportsTextureSampleCount:4]?4:1));
    if(![_device supportsTextureSampleCount:_samples]) {
        report(@"指定したMSAAのサンプル数を利用できません。");return nil;
    }
    _queue=[_device newCommandQueue];
    NSError *error=nil;
    id<MTLLibrary> lib=[_device newLibraryWithSource:@(scene->shader) options:nil error:&error];
    if(!lib){report(error.localizedDescription);return nil;}
    // Opaque scenery and fish let Metal reject hidden fragments before shading them.
    // Animal geometry includes partially transparent pelvic rays and tail fans.
    _world=[self pipeline:lib vertex:@"habitatVertex" fragment:@"habitatFragment" blend:Replace];
    _occludedWorld=[self pipeline:lib vertex:@"habitatVertex" fragment:@"occludedHabitatFragment" blend:Replace];
    _blendedWorld=[self pipeline:lib vertex:@"habitatVertex" fragment:@"habitatFragment" blend:SourceOver];
    _occludedBlendedWorld=[self pipeline:lib vertex:@"habitatVertex" fragment:@"occludedHabitatFragment" blend:SourceOver];
    _gatherDepths=[_device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"gatherDepths"] error:&error];
    if(!_gatherDepths){report(error.localizedDescription);return nil;}
    _ssao=[_device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"screenOcclusion"] error:&error];
    if(!_ssao){report(error.localizedDescription);return nil;}
    _filterAO=[_device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"filterOcclusion"] error:&error];
    if(!_filterAO){report(error.localizedDescription);return nil;}
    _lightShafts=[_device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"lightShafts"] error:&error];
    if(!_lightShafts){report(error.localizedDescription);return nil;}
    MTLTextureDescriptor *volume=[MTLTextureDescriptor new];
    volume.textureType=MTLTextureType3D;
    volume.pixelFormat=MTLPixelFormatR16Float;
    volume.width=208; volume.height=128; volume.depth=41;
    volume.storageMode=MTLStorageModePrivate;
    volume.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _volume=[_device newTextureWithDescriptor:volume];
    if(!_volume){report(@"水中の光を記録するテクスチャを作成できません。");return nil;}
    // Horizontal XZ slices, with height along the depth of the texture.
    if(!scene->canopy || scene->canopyBytes!=CanopyX*CanopyZ*CanopyY){
        report(@"水草の陰を記録するデータのサイズが一致しません。");return nil;
    }
    MTLTextureDescriptor *canopy=[MTLTextureDescriptor new];
    canopy.textureType=MTLTextureType3D;
    canopy.pixelFormat=MTLPixelFormatR8Unorm;
    canopy.width=CanopyX; canopy.height=CanopyZ; canopy.depth=CanopyY;
    canopy.usage=MTLTextureUsageShaderRead;
    _canopy=[_device newTextureWithDescriptor:canopy];
    if(!_canopy){report(@"水草の陰を記録するテクスチャを作成できません。");return nil;}
    [_canopy replaceRegion:MTLRegionMake3D(0,0,0,CanopyX,CanopyZ,CanopyY) mipmapLevel:0 slice:0
                 withBytes:scene->canopy bytesPerRow:CanopyX bytesPerImage:CanopyX*CanopyZ];
    _transmit=[self pipeline:lib vertex:@"habitatVertex" fragment:@"transmitFragment" blend:Transmit];
    _scatter=[self pipeline:lib vertex:@"habitatVertex" fragment:@"scatterFragment" blend:Scatter];
    _sky=[self pipeline:lib vertex:@"skyVertex" fragment:@"skyFragment" blend:Replace];
    _reflection=[self pipeline:lib vertex:@"mirrorVertex" fragment:@"mirrorFragment" blend:Replace samples:1 depth:depthFormat];
    _present=[self pipeline:lib vertex:@"skyVertex" fragment:@"presentScene" blend:Replace
                     samples:1 depth:MTLPixelFormatInvalid];
    _exterior=[self pipeline:lib vertex:@"skyVertex" fragment:@"presentExterior" blend:Replace
                     samples:1 depth:MTLPixelFormatInvalid];
    if(!_present||!_exterior)return nil;
    _extractLight=[_device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"extractLight"] error:&error];
    if(!_extractLight){report(error.localizedDescription);return nil;}
    _spreadLight=[_device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"spreadLight"] error:&error];
    if(!_spreadLight){report(error.localizedDescription);return nil;}
    _gatherForeground=[_device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"gatherForeground"] error:&error];
    if(!_gatherForeground){report(error.localizedDescription);return nil;}
    _softenForeground=[_device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"softenForeground"] error:&error];
    if(!_softenForeground){report(error.localizedDescription);return nil;}
    MTLTextureDescriptor *mirror=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:colorFormat
                                                                              width:1024 height:512 mipmapped:YES];
    mirror.storageMode=MTLStorageModePrivate;
    mirror.usage=MTLTextureUsageRenderTarget|MTLTextureUsageShaderRead;
    _mirror=[_device newTextureWithDescriptor:mirror];
    if(!_mirror)return nil;
    _mirrorDepth=[self target:depthFormat width:_mirror.width height:_mirror.height samples:1 readback:NO];
    // The pane always covers the same 22 by 6.64 world units. Its soft,
    // low-contrast reflection only uses the first two mip reductions.
    mirror.width=640; mirror.height=192; mirror.mipmapLevelCount=3;
    _glass=[_device newTextureWithDescriptor:mirror];
    _glassDepth=[self target:depthFormat width:mirror.width height:mirror.height samples:1 readback:NO];
    if(!_reflection||!_mirrorDepth||!_glass||!_glassDepth)return nil;
    _depthOnly=[self pipeline:lib vertex:@"shadowVertex" fragment:nil blend:Replace];
    _shellDepthOnly=[self pipeline:lib vertex:@"habitatVertex" fragment:nil blend:Replace];
    _layeredShell=[self pipeline:lib vertex:@"habitatVertex" fragment:@"layeredShellFragment" blend:SourceOver];
    _shell=[self pipeline:lib vertex:@"habitatVertex" fragment:@"shellFragment" blend:Replace];
    _copyScene=[self pipeline:lib vertex:@"skyVertex" fragment:@"copyScene" blend:Replace];
    _focusBackground=[self pipeline:lib vertex:@"skyVertex" fragment:@"focusBackground" blend:Replace];
    _motes=[self pipeline:lib vertex:@"particleVertex" fragment:@"particleFragment" blend:SourceOver];
    _bubbles=[self pipeline:lib vertex:@"bubbleVertex" fragment:@"bubbleFragment" blend:SourceOver];
    if(scene->vertexBytes%sizeof(AquaVertex) || scene->bubbleCount>scene->vertexBytes/sizeof(AquaVertex)) {
        report(@"気泡の頂点データの長さが不正です。");return nil;
    }
    _vertices=[_device newBufferWithBytes:scene->vertices length:scene->vertexBytes options:MTLResourceStorageModeShared];
    _indices=[_device newBufferWithBytes:scene->indices length:sizeof(uint32_t)*scene->indexCount options:MTLResourceStorageModeShared];
    MTLDepthStencilDescriptor *depth=[MTLDepthStencilDescriptor new];
    depth.depthCompareFunction=MTLCompareFunctionLess;
    depth.depthWriteEnabled=YES;
    _depthWrite=[_device newDepthStencilStateWithDescriptor:depth];
    depth.depthWriteEnabled=NO;
    _depthRead=[_device newDepthStencilStateWithDescriptor:depth];
    depth.depthCompareFunction=MTLCompareFunctionAlways;
    _depthAlways=[_device newDepthStencilStateWithDescriptor:depth];
    MTLTextureDescriptor *sd=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:depthFormat width:2048 height:2048 mipmapped:NO];
    sd.storageMode=MTLStorageModePrivate;
    sd.usage=MTLTextureUsageShaderRead|MTLTextureUsageRenderTarget;
    _pigment=[self pigmentMap:scene];
    _shadow=[_device newTextureWithDescriptor:sd];
    // A texel in the coverage map represents four light rays. Keep the
    // unfiltered full-resolution depth for shadows at points of contact.
    NSUInteger side=_shadow.width/2;
    _bedDepth=[self target:depthFormat width:side height:side samples:1 readback:NO];
    MTLTextureDescriptor *bands=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                                                               width:side height:side mipmapped:YES];
    bands.storageMode=MTLStorageModePrivate;
    bands.mipmapLevelCount=5; // Raw coverage and four penumbra widths.
    bands.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _shadowBands=[_device newTextureWithDescriptor:bands];
    _classifyShadows=[_device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"classifyShadows"] error:&error];
    if(!_classifyShadows){report(error.localizedDescription);return nil;}
    MTLTextureDescriptor *soft=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatR8Unorm
                                                                              width:side/2 height:side/2 mipmapped:NO];
    soft.storageMode=MTLStorageModePrivate;
    soft.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
    _penumbra=[_device newTextureWithDescriptor:soft];
    _resolvePenumbra=[_device newComputePipelineStateWithFunction:[lib newFunctionWithName:@"resolvePenumbra"] error:&error];
    if(!_resolvePenumbra || !_bedDepth || !_shadowBands || !_penumbra) {
        report(error.localizedDescription ?: @"砂面の影を計算する準備ができません。");return nil;
    }
    if(!_queue||!_world||!_occludedWorld||!_blendedWorld||!_occludedBlendedWorld||
       !_sky||!_depthOnly||!_transmit||!_scatter||!_motes||!_bubbles||!_shellDepthOnly||
       !_layeredShell||!_shell||!_copyScene||!_focusBackground||!_vertices||!_indices||!_pigment||
       !_shadow||!_depthWrite||!_depthRead||!_depthAlways){
        report(@"Metal の描画リソースを作成できません。");return nil;
    }
    return self;
}
- (BOOL)prepareSceneWidth:(NSUInteger)width height:(NSUInteger)height {
    if(_backdrop.width==width && _backdrop.height==height && _shellDepth && _opaqueDepth &&
       _sceneDepth && (_samples==1 || _multisampleColor))return YES;
    _backdrop=[self target:colorFormat width:width height:height samples:1 readback:NO];
    _shellDepth=[self target:depthFormat width:width height:height samples:1 readback:NO];
    _opaqueDepth=[self target:depthFormat width:width height:height samples:1 readback:NO];
    _sceneDepth=[self target:depthFormat width:width height:height samples:_samples readback:NO];
    if(_samples>1)_multisampleColor=[self target:colorFormat width:width height:height samples:_samples readback:NO];
    return _backdrop && _shellDepth && _opaqueDepth && _sceneDepth && (_samples==1 || _multisampleColor);
}
- (void)bindMesh:(id<MTLRenderCommandEncoder>)enc draw:(const AquaDraw *)draw {
    [enc setVertexBuffer:_vertices offset:0 atIndex:0];
    [enc setVertexBytes:&draw->frame length:sizeof(draw->frame) atIndex:1];
    [enc setVertexBuffer:_poses offset:0 atIndex:2];
    [enc setVertexBuffer:_rigs offset:0 atIndex:3];
}
- (void)bindSurfaces:(id<MTLRenderCommandEncoder>)enc draw:(const AquaDraw *)draw {
    [self bindMesh:enc draw:draw];
    [enc setFragmentBytes:&draw->frame length:sizeof(draw->frame) atIndex:1];
    [enc setFragmentBytes:&draw->waves length:sizeof(draw->waves) atIndex:3];
    [enc setFragmentTexture:_shadow atIndex:0];
    [enc setFragmentTexture:_shellDepth atIndex:1];
    [enc setFragmentTexture:_pigment atIndex:4];
    [enc setFragmentTexture:_volume atIndex:6];
    [enc setFragmentTexture:_shadowBands atIndex:8];
    [enc setFragmentTexture:_penumbra atIndex:9];
    [enc setFragmentTexture:_canopy atIndex:10];
    [enc setVertexTexture:_volume atIndex:6];
}
- (void)draw:(id<MTLRenderCommandEncoder>)enc from:(NSUInteger)first to:(NSUInteger)end {
    [enc drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:end-first indexType:MTLIndexTypeUInt32
                   indexBuffer:_indices indexBufferOffset:sizeof(uint32_t)*first];
}
- (void)drawLayeredShell:(id<MTLRenderCommandEncoder>)enc distant:(uint32_t)distant {
    // The background lens needs the opaque depth behind translucent tissue.
    [enc setDepthStencilState:distant?_depthRead:_depthWrite];
    [enc setFragmentBytes:&distant length:sizeof(distant) atIndex:0];
    [enc setRenderPipelineState:_layeredShell];
    [self draw:enc from:_scene->shellStart to:_scene->translucentStart];
}
- (void)drawThinLayers:(id<MTLRenderCommandEncoder>)enc layer:(uint32_t)layer daylight:(BOOL)daylight {
    // Both fins and shrimp appendages straddle the focus pass.
    NSUInteger end=_scene->reflectionStart;
    [enc setDepthStencilState:_depthRead];
    [enc setFragmentBytes:&layer length:sizeof(layer) atIndex:0];
    [enc setRenderPipelineState:_transmit];
    [self draw:enc from:_scene->translucentStart to:end];
    [enc setRenderPipelineState:_scatter];
    [self draw:enc from:_scene->translucentStart to:end];
    if(layer==AquaDistantDetail)return;
    [enc setRenderPipelineState:_motes];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:6 instanceCount:320];
    if(daylight && _scene->bubbleCount) {
        [enc setRenderPipelineState:_bubbles];
        NSUInteger offset=_scene->vertexBytes-_scene->bubbleCount*sizeof(AquaVertex);
        [enc setVertexBuffer:_vertices offset:offset atIndex:0];
        [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:6 instanceCount:_scene->bubbleCount];
    }
}
// Keep the full-resolution scene in its usual format. Only the reduced
// light buffers need extra precision for small, slowly moving highlights.
- (BOOL)encodeBloom:(id<MTLCommandBuffer>)cmd scene:(id<MTLTexture>)scene
              frame:(const AquaFrame *)frame foreground:(BOOL)foreground {
    NSUInteger w=(scene.width+AquaBloomBlock-1)/AquaBloomBlock;
    NSUInteger h=(scene.height+AquaBloomBlock-1)/AquaBloomBlock;
    if(!_highlights || !_bloom || !_glow || _highlights.width!=w || _highlights.height!=h) {
        MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA16Float
                                                                                  width:w height:h mipmapped:NO];
        d.storageMode=MTLStorageModePrivate;
        d.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
        _highlights=[_device newTextureWithDescriptor:d];
        _bloom=[_device newTextureWithDescriptor:d];
        d.width=(w+AquaBloomScale-1)/AquaBloomScale;
        d.height=(h+AquaBloomScale-1)/AquaBloomScale;
        _glow=[_device newTextureWithDescriptor:d];
        if(!_highlights || !_bloom || !_glow)return NO;
    }
    id<MTLComputeCommandEncoder> enc=[cmd computeCommandEncoder];
    if(!enc)return NO;
    enc.label=@"Light around the brightest reflections";
    MTLSize threads=MTLSizeMake(8,8,1);
    [enc setComputePipelineState:_extractLight];
    [enc setTexture:scene atIndex:0];
    [enc setTexture:_highlights atIndex:1];
    [enc setTexture:foreground?_foreground:scene atIndex:2];
    [enc setBytes:frame length:sizeof(*frame) atIndex:0];
    [enc dispatchThreadgroups:MTLSizeMake((w+7)/8,(h+7)/8,1) threadsPerThreadgroup:threads];
    [enc setComputePipelineState:_spreadLight];
    for(int i=0;i<2;i++) {
        id<MTLTexture> dst=i?_glow:_bloom;
        float stride=i?AquaBloomScale:1;
        [enc setBytes:&stride length:sizeof(stride) atIndex:0];
        [enc setTexture:i?_bloom:_highlights atIndex:0];
        [enc setTexture:dst atIndex:1];
        [enc dispatchThreadgroups:MTLSizeMake((dst.width+7)/8,(dst.height+7)/8,1) threadsPerThreadgroup:threads];
    }
    [enc endEncoding];
    return YES;
}
- (BOOL)encodeForeground:(id<MTLCommandBuffer>)cmd scene:(id<MTLTexture>)scene
                   frame:(const AquaFrame *)frame reach:(float)reach {
    NSUInteger w=(scene.width+1)/2,h=(scene.height+1)/2;
    if(!_foregroundTemp || !_foreground || _foreground.width!=w || _foreground.height!=h) {
        MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRGBA8Unorm
                                                                                  width:w height:h mipmapped:NO];
        d.storageMode=MTLStorageModePrivate;
        d.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
        _foreground=[_device newTextureWithDescriptor:d];
        _foregroundTemp=[_device newTextureWithDescriptor:d];
        if(!_foreground || !_foregroundTemp)return NO;
    }
    id<MTLComputeCommandEncoder> enc=[cmd computeCommandEncoder];
    if(!enc)return NO;
    enc.label=@"Foreground focus across opaque and transparent surfaces";
    MTLSize groups=MTLSizeMake((w+7)/8,(h+7)/8,1),threads=MTLSizeMake(8,8,1);
    [enc setComputePipelineState:_gatherForeground];
    [enc setTexture:scene atIndex:0];
    [enc setTexture:_opaqueDepth atIndex:1];
    [enc setTexture:_shellDepth atIndex:2];
    [enc setTexture:_foreground atIndex:3];
    [enc setBytes:frame length:sizeof(*frame) atIndex:0];
    [enc dispatchThreadgroups:groups threadsPerThreadgroup:threads];
    [enc setComputePipelineState:_softenForeground];
    [enc setBytes:&reach length:sizeof(reach) atIndex:1];
    for(int i=0;i<2;i++) {
        int axis[2]={1-i,i};
        [enc setBytes:axis length:sizeof(axis) atIndex:0];
        [enc setTexture:i?_foregroundTemp:_foreground atIndex:0];
        [enc setTexture:i?_foreground:_foregroundTemp atIndex:1];
        [enc dispatchThreadgroups:groups threadsPerThreadgroup:threads];
    }
    [enc endEncoding];
    return YES;
}
- (BOOL)encodeOcclusion:(id<MTLCommandBuffer>)cmd width:(NSUInteger)width height:(NSUInteger)height
                  draw:(const AquaDraw *)draw {
    NSUInteger w=(width+1)/2, h=(height+1)/2;
    if(!_aoRaw || !_aoPairs || !_aoMap || !_aoDepth || _aoDepth.width!=w || _aoDepth.height!=h) {
        _aoDepth=[self target:depthFormat width:w height:h samples:1 readback:NO];
        MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:MTLPixelFormatRG16Float
                                                                                  width:w height:h mipmapped:NO];
        d.storageMode=MTLStorageModePrivate;
        d.usage=MTLTextureUsageShaderRead|MTLTextureUsageShaderWrite;
        _aoRaw=[_device newTextureWithDescriptor:d];
        _aoMap=[_device newTextureWithDescriptor:d];
        d.pixelFormat=MTLPixelFormatRG32Float;
        _aoPairs=[_device newTextureWithDescriptor:d];
        if(!_aoDepth || !_aoRaw || !_aoPairs || !_aoMap)return NO;
    }
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.depthAttachment.texture=_aoDepth;
    pass.depthAttachment.loadAction=MTLLoadActionClear;
    pass.depthAttachment.storeAction=MTLStoreActionStore;
    pass.depthAttachment.clearDepth=1.;
    id<MTLRenderCommandEncoder> enc=[cmd renderCommandEncoderWithDescriptor:pass];
    enc.label=@"Opaque camera depth for SSAO";
    [enc setRenderPipelineState:_shellDepthOnly];
    [enc setDepthStencilState:_depthWrite];
    [self bindMesh:enc draw:draw];
    [self draw:enc from:0 to:_scene->shellStart];
    if(draw->frame.lightRight[3]>0.)[self draw:enc from:_scene->outerStart to:_scene->indexCount];
    [enc endEncoding];

    id<MTLComputeCommandEncoder> ao=[cmd computeCommandEncoder];
    ao.label=@"Gather opaque and cuticle depths";
    [ao setComputePipelineState:_gatherDepths];
    [ao setTexture:_aoDepth atIndex:0];
    [ao setTexture:_shellDepth atIndex:1];
    [ao setTexture:_aoPairs atIndex:2];
    MTLSize groups=MTLSizeMake((w+7)/8,(h+7)/8,1), threads=MTLSizeMake(8,8,1);
    [ao dispatchThreadgroups:groups threadsPerThreadgroup:threads];
    [ao endEncoding];
    ao=[cmd computeCommandEncoder];
    ao.label=@"Half-resolution ambient occlusion";
    [ao setComputePipelineState:_ssao];
    [ao setTexture:_aoPairs atIndex:0];
    [ao setTexture:_aoRaw atIndex:1];
    [ao setBytes:&draw->frame length:sizeof(draw->frame) atIndex:1];
    [ao dispatchThreadgroups:groups threadsPerThreadgroup:threads];
    [ao endEncoding];
    ao=[cmd computeCommandEncoder];
    ao.label=@"Depth-aware SSAO filter";
    [ao setComputePipelineState:_filterAO];
    [ao setTexture:_aoRaw atIndex:0];
    [ao setTexture:_aoMap atIndex:1];
    [ao dispatchThreadgroups:groups threadsPerThreadgroup:threads];
    [ao endEncoding];
    return YES;
}
- (BOOL)encodeBedShadows:(id<MTLCommandBuffer>)cmd draw:(const AquaDraw *)draw {
    // The bare substrate is static in light space, independent of the camera.
    if(memcmp(_bedLight,draw->frame.light,sizeof(_bedLight))) {
        MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
        pass.depthAttachment.texture=_bedDepth;
        pass.depthAttachment.loadAction=MTLLoadActionClear;
        pass.depthAttachment.storeAction=MTLStoreActionStore;
        pass.depthAttachment.clearDepth=1.;
        id<MTLRenderCommandEncoder> enc=[cmd renderCommandEncoderWithDescriptor:pass];
        if(!enc)return NO;
        enc.label=@"Bare sand as seen from the light";
        [enc setRenderPipelineState:_depthOnly];
        [enc setDepthStencilState:_depthWrite];
        [self bindMesh:enc draw:draw];
        [self draw:enc from:0 to:_scene->sandEnd];
        [enc endEncoding];
    }

    id<MTLComputeCommandEncoder> bands=[cmd computeCommandEncoder];
    if(!bands)return NO;
    bands.label=@"Shadow coverage by distance above sand";
    [bands setComputePipelineState:_classifyShadows];
    [bands setTexture:_shadow atIndex:0];
    [bands setTexture:_bedDepth atIndex:1];
    [bands setTexture:_shadowBands atIndex:2];
    [bands setBytes:&draw->frame length:sizeof(draw->frame) atIndex:1];
    [bands dispatchThreadgroups:MTLSizeMake(_bedDepth.width/8,_bedDepth.height/8,1)
          threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [bands endEncoding];
    id<MTLBlitCommandEncoder> filter=[cmd blitCommandEncoder];
    if(!filter)return NO;
    [filter generateMipmapsForTexture:_shadowBands];
    [filter endEncoding];

    id<MTLComputeCommandEncoder> soft=[cmd computeCommandEncoder];
    if(!soft)return NO;
    soft.label=@"Resolve penumbra over the bed";
    [soft setComputePipelineState:_resolvePenumbra];
    [soft setTexture:_shadowBands atIndex:0];
    [soft setTexture:_penumbra atIndex:1];
    [soft dispatchThreadgroups:MTLSizeMake(_penumbra.width/8,_penumbra.height/8,1)
          threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [soft endEncoding];
    return YES;
}
- (BOOL)encodeReflection:(id<MTLCommandBuffer>)cmd draw:(const AquaDraw *)draw rear:(uint32_t)rear {
    id<MTLTexture> image=rear?_glass:_mirror;
    MTLRenderPassDescriptor *mirror=[MTLRenderPassDescriptor renderPassDescriptor];
    mirror.colorAttachments[0].texture=image;
    mirror.colorAttachments[0].loadAction=MTLLoadActionClear;
    mirror.colorAttachments[0].clearColor=MTLClearColorMake(0,0,0,0);
    mirror.colorAttachments[0].storeAction=MTLStoreActionStore;
    mirror.depthAttachment.texture=rear?_glassDepth:_mirrorDepth;
    mirror.depthAttachment.loadAction=MTLLoadActionClear;
    mirror.depthAttachment.storeAction=MTLStoreActionDontCare;
    id<MTLRenderCommandEncoder> enc=[cmd renderCommandEncoderWithDescriptor:mirror];
    if(!enc)return NO;
    enc.label=rear?@"Rear glass":@"Reflected planting and swimmers";
    [self bindMesh:enc draw:draw];
    [enc setVertexBytes:&rear length:sizeof(rear) atIndex:4];
    [enc setRenderPipelineState:_reflection];
    [enc setDepthStencilState:_depthWrite];
    NSUInteger end=draw->frame.lightRight[3]>0.?_scene->indexCount:_scene->outerStart;
    [self draw:enc from:_scene->reflectionStart to:end];
    [enc endEncoding];
    id<MTLBlitCommandEncoder> filter=[cmd blitCommandEncoder];
    if(!filter)return NO;
    [filter generateMipmapsForTexture:image];
    [filter endEncoding];
    return YES;
}
- (id<MTLCommandBuffer>)encode:(id<MTLTexture>)output delta:(double)dt {
    // The caller owns a single resolved image. All intermediate color and
    // depth attachments, including MSAA storage, belong to this renderer.
    NSUInteger width=output.width,height=output.height;
    if(!width||!height||output.sampleCount!=1||output.pixelFormat!=colorFormat)return nil;
    // Preserve the camera framing even when the scaled dimensions round differently.
    float aspect=(float)((double)width/height);
    if(_lightweight) {
        width=MAX(1,(width*85+50)/100);
        height=MAX(1,(height*85+50)/100);
    }
    if(![self prepareSceneWidth:width height:height])return nil;
    AquaDraw draw;
    if(!aqua_frame(_scene->state,dt,aspect,&draw,sizeof(draw))) {
        report(@"Rust と描画側のデータ配置が一致しません。");return nil;
    }
    if(!draw.poses || !draw.poseBytes || draw.poseBytes>_device.maxBufferLength || draw.poseBytes%sizeof(AquaPose) ||
       !draw.rigs || !draw.rigBytes || draw.rigBytes>_device.maxBufferLength || draw.rigBytes%sizeof(AquaShrimpRig) ||
       draw.rigBytes/sizeof(AquaShrimpRig)!=_scene->pigmentLayers) {
        report(@"姿勢またはエビの描画データの長さが不正です。");return nil;
    }
    // All passes bind the same immutable pair. The default command buffer
    // retains both resources until completion, including across view changes.
    _poses=[_device newBufferWithBytes:draw.poses length:draw.poseBytes options:MTLResourceStorageModeShared];
    _rigs=[_device newBufferWithBytes:draw.rigs length:draw.rigBytes options:MTLResourceStorageModeShared];
    if(!_poses||!_rigs){report(@"姿勢と脚の描画バッファを確保できません。");return nil;}
    _ssaoEnabled=aqua_ssao(_scene->state);
    id<MTLCommandBuffer> cmd=[_queue commandBuffer];
    MTLRenderPassDescriptor *pass=[MTLRenderPassDescriptor renderPassDescriptor];
    pass.depthAttachment.texture=_shadow;
    pass.depthAttachment.loadAction=MTLLoadActionClear;
    pass.depthAttachment.storeAction=MTLStoreActionStore;
    pass.depthAttachment.clearDepth=1.;
    id<MTLRenderCommandEncoder> enc=[cmd renderCommandEncoderWithDescriptor:pass];
    enc.label=@"Light and silhouettes";
    [enc setRenderPipelineState:_depthOnly];
    [enc setDepthStencilState:_depthWrite];
    [self bindMesh:enc draw:&draw];
    [self draw:enc from:0 to:_scene->shellStart];
    if(draw.frame.lightRight[3]>0.)[self draw:enc from:_scene->outerStart to:_scene->indexCount];
    [enc endEncoding];

    if(![self encodeBedShadows:cmd draw:&draw])return nil;

    id<MTLComputeCommandEncoder> light=[cmd computeCommandEncoder];
    if(!light)return nil;
    light.label=@"Sunlight along view rays";
    [light setComputePipelineState:_lightShafts];
    [light setTexture:_shadow atIndex:0];
    [light setTexture:_volume atIndex:1];
    [light setBytes:&draw.frame length:sizeof(draw.frame) atIndex:1];
    [light dispatchThreadgroups:MTLSizeMake((_volume.width+7)/8,(_volume.height+7)/8,1)
          threadsPerThreadgroup:MTLSizeMake(8,8,1)];
    [light endEncoding];

    pass.depthAttachment.texture=_shellDepth;
    enc=[cmd renderCommandEncoderWithDescriptor:pass];
    enc.label=@"Cuticle and fin layer separators";
    [enc setRenderPipelineState:_shellDepthOnly];
    [enc setDepthStencilState:_depthWrite];
    [self bindMesh:enc draw:&draw];
    // Reserve [0,.5) for the nearest cuticle, including its use by SSAO.
    // Where there is no cuticle the nearest tetra fan occupies [.5,1).
    [enc setViewport:(MTLViewport){0,0,width,height,0,.5}];
    [self draw:enc from:_scene->shellStart to:_scene->translucentStart];
    [enc setViewport:(MTLViewport){0,0,width,height,.5,1}];
    [self draw:enc from:_scene->translucentStart to:_scene->tetraTailEnd];
    [enc endEncoding];

    if(_ssaoEnabled && ![self encodeOcclusion:cmd width:width height:height draw:&draw])return nil;

    // The mirror includes an overscan strip for rays bent beyond the viewport.
    // Its depth is local to this pass. Clear alpha denotes open water.
    if(draw.frame.lightRight[3]>0. || draw.frame.forward[1]+draw.frame.upTan[1]*draw.frame.upTan[3]>0.) {
        if(![self encodeReflection:cmd draw:&draw rear:NO])return nil;
    }
    // Skip the back pane when every corner of the view faces away.
    float spreadZ=draw.frame.upTan[3]*(fabsf(draw.frame.upTan[2])+
                  draw.frame.rightAspect[3]*fabsf(draw.frame.rightAspect[2]));
    if(draw.frame.forward[2]<spreadZ) {
        if(![self encodeReflection:cmd draw:&draw rear:YES])return nil;
    }

    pass.colorAttachments[0].texture=_samples>1?_multisampleColor:_backdrop;
    pass.colorAttachments[0].loadAction=MTLLoadActionClear;
    pass.colorAttachments[0].storeAction=_samples>1?MTLStoreActionStoreAndMultisampleResolve:MTLStoreActionStore;
    pass.depthAttachment.texture=_sceneDepth;
    if(_samples>1) {
        pass.colorAttachments[0].resolveTexture=_backdrop;
        pass.depthAttachment.resolveTexture=_opaqueDepth;
        pass.depthAttachment.depthResolveFilter=MTLMultisampleDepthResolveFilterMin;
        pass.depthAttachment.storeAction=MTLStoreActionStoreAndMultisampleResolve;
    }
    BOOL focus=draw.frame.focus[1]>0.;
    float reach=.5f*height*draw.frame.focus[3];
    BOOL foreground=reach>.24f;
    // Reuse the background focus input for the final resolved image once
    // the background pass has finished. Only allocate its depth for close-ups.
    if(_focusColor.width!=width || _focusColor.height!=height) {
        _focusColor=[self target:colorFormat width:width height:height samples:1 readback:NO];
        if(!_focusColor)return nil;
    }
    MTLRenderPassDescriptor *opaquePass=pass;
    if(focus) {
        if(_focusDepth.width!=width || _focusDepth.height!=height) {
            _focusDepth=[self target:depthFormat width:width height:height samples:1 readback:NO];
            if(!_focusDepth)return nil;
        }
        // Resolve the background before applying the close-up lens.
        opaquePass=[pass copy];
        if(_samples>1) {
            opaquePass.colorAttachments[0].resolveTexture=_focusColor;
            // Keep individual samples where the in-focus flank meets a
            // translucent fin. Replacing them with their average leaves a halo.
            opaquePass.colorAttachments[0].storeAction=MTLStoreActionStoreAndMultisampleResolve;
            opaquePass.depthAttachment.resolveTexture=_focusDepth;
        } else {
            opaquePass.colorAttachments[0].texture=_focusColor;
        }
    }
    enc=[cmd renderCommandEncoderWithDescriptor:opaquePass];
    enc.label=@"Habitat and tissue behind the cuticle";
    [self bindSurfaces:enc draw:&draw];
    [enc setRenderPipelineState:_sky];
    [enc setFragmentTexture:_mirror atIndex:7];
    [enc setFragmentTexture:_glass atIndex:11];
    [enc setDepthStencilState:_depthRead];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [enc setRenderPipelineState:_ssaoEnabled?_occludedWorld:_world];
    if(_ssaoEnabled) {
        float viewport[2]={(float)width,(float)height};
        [enc setFragmentTexture:_aoMap atIndex:5];
        [enc setFragmentBytes:viewport length:sizeof(viewport) atIndex:2];
    }
    [enc setDepthStencilState:_depthWrite];
    [self draw:enc from:0 to:_scene->opaqueEnd];
    if(draw.frame.lightRight[3]>0.)[self draw:enc from:_scene->outerStart to:_scene->indexCount];
    if(_scene->opaqueEnd<_scene->shellStart) {
        [enc setRenderPipelineState:_ssaoEnabled?_occludedBlendedWorld:_blendedWorld];
        [self draw:enc from:_scene->opaqueEnd to:_scene->shellStart];
    }
    if(focus) {
        [self drawThinLayers:enc layer:AquaDistantDetail daylight:NO];
        [self drawLayeredShell:enc distant:YES];
        [enc endEncoding];
        if(_samples==1) {
            id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
            [blit copyFromTexture:_sceneDepth toTexture:_focusDepth];
            [blit endEncoding];
        }
        pass.colorAttachments[0].loadAction=_samples>1?MTLLoadActionLoad:MTLLoadActionDontCare;
        pass.depthAttachment.loadAction=MTLLoadActionLoad;
        enc=[cmd renderCommandEncoderWithDescriptor:pass];
        enc.label=@"Close-up focus and translucent detail";
        [self bindSurfaces:enc draw:&draw];
        [enc setRenderPipelineState:_focusBackground];
        [enc setDepthStencilState:_depthAlways];
        uint32_t preserveSamples=_samples>1;
        [enc setFragmentBytes:&preserveSamples length:sizeof(preserveSamples) atIndex:0];
        [enc setFragmentTexture:_focusColor atIndex:2];
        [enc setFragmentTexture:_focusDepth atIndex:3];
        [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    }
    [self drawLayeredShell:enc distant:NO];
    [self drawThinLayers:enc layer:AquaBehindShell daylight:draw.frame.light[3]>.5];
    [enc endEncoding];

    id<MTLTexture> scene=_focusColor;
    MTLRenderPassDescriptor *finish=[MTLRenderPassDescriptor renderPassDescriptor];
    MTLRenderPassColorAttachmentDescriptor *color=finish.colorAttachments[0];
    if(_samples>1) {
        // Resolve after the shell and all foreground layers, before any scaling.
        color.texture=_multisampleColor;
        color.loadAction=MTLLoadActionLoad;
        color.resolveTexture=scene;
        color.storeAction=MTLStoreActionMultisampleResolve;
    }else{
        // _copyScene supplies the background before the foreground layers.
        color.texture=scene;
        color.loadAction=MTLLoadActionClear;
        color.storeAction=MTLStoreActionStore;
        id<MTLBlitCommandEncoder> blit=[cmd blitCommandEncoder];
        [blit copyFromTexture:_sceneDepth toTexture:_opaqueDepth];
        [blit endEncoding];
    }
    finish.depthAttachment.texture=_sceneDepth;
    finish.depthAttachment.loadAction=MTLLoadActionLoad;
    finish.depthAttachment.storeAction=MTLStoreActionDontCare;
    enc=[cmd renderCommandEncoderWithDescriptor:finish];
    enc.label=@"Diffuse shell transmission and foreground";
    [self bindSurfaces:enc draw:&draw];
    [enc setFragmentTexture:_backdrop atIndex:2];
    [enc setFragmentTexture:_opaqueDepth atIndex:3];
    if(_samples==1) {
        [enc setRenderPipelineState:_copyScene];
        // Disable depth testing when copying pixels already in the depth buffer.
        [enc setDepthStencilState:_depthAlways];
        [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    }
    [enc setRenderPipelineState:_shell];
    [enc setDepthStencilState:_depthWrite];
    [self draw:enc from:_scene->shellStart to:_scene->translucentStart];
    [self drawThinLayers:enc layer:AquaForeground daylight:draw.frame.light[3]>.5];
    [enc endEncoding];
    if(focus && foreground && ![self encodeForeground:cmd scene:scene frame:&draw.frame reach:reach])return nil;
    // The plant guide uses a separate identification palette.
    BOOL bloom=draw.frame.forward[3]==0.;
    if(bloom && ![self encodeBloom:cmd scene:scene frame:&draw.frame foreground:(focus && foreground)])return nil;
    MTLRenderPassDescriptor *present=[MTLRenderPassDescriptor renderPassDescriptor];
    present.colorAttachments[0].texture=output;
    present.colorAttachments[0].loadAction=MTLLoadActionDontCare;
    present.colorAttachments[0].storeAction=MTLStoreActionStore;
    enc=[cmd renderCommandEncoderWithDescriptor:present];
    if(!enc)return nil;
    enc.label=@"Lens focus, bloom and display tone curve";
    BOOL outside=aqua_outside(_scene->state);
    [enc setRenderPipelineState:outside?_exterior:_present];
    if(outside)[enc setFragmentBytes:&draw.waves length:sizeof(draw.waves) atIndex:2];
    uint32_t upscale=_lightweight;
    [enc setFragmentBytes:&draw.frame length:sizeof(draw.frame) atIndex:0];
    [enc setFragmentBytes:&upscale length:sizeof(upscale) atIndex:1];
    [enc setFragmentTexture:scene atIndex:0];
    [enc setFragmentTexture:(focus && foreground)?_foreground:scene atIndex:1];
    [enc setFragmentTexture:_opaqueDepth atIndex:2];
    [enc setFragmentTexture:_shellDepth atIndex:3];
    [enc setFragmentTexture:bloom?_bloom:scene atIndex:4];
    [enc setFragmentTexture:bloom?_glow:scene atIndex:5];
    if(outside)[enc setFragmentTexture:_mirror atIndex:6];
    [enc drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
    [enc endEncoding];
    memcpy(_bedLight,draw.frame.light,sizeof(_bedLight));
    return cmd;
}
- (id<MTLTexture>)target:(MTLPixelFormat)format width:(NSUInteger)width height:(NSUInteger)height samples:(NSUInteger)count readback:(BOOL)readback {
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:width height:height mipmapped:NO];
    d.textureType=count>1?MTLTextureType2DMultisample:MTLTextureType2D;
    d.sampleCount=count;
    d.storageMode=readback?MTLStorageModeShared:MTLStorageModePrivate;
    d.usage=MTLTextureUsageRenderTarget;
    if(count==1 && !readback)d.usage|=MTLTextureUsageShaderRead;
    return [_device newTextureWithDescriptor:d];
}
- (BOOL)snapshot:(NSString *)path benchmark:(AquaBenchmark *)benchmark {
    NSUInteger w=benchmark?benchmark->width:1600,h=benchmark?benchmark->height:1000;
    id<MTLTexture> color=[self target:colorFormat width:w height:h samples:1 readback:YES];
    if(!color)return NO;
    NSUInteger frames=1;
    if(benchmark) {
        frames=sizeof(benchmark->frames)/sizeof(benchmark->frames[0]);
        size_t len=sizeof(benchmark->model);
        if(sysctlbyname("hw.model",benchmark->model,&len,NULL,0)!=0 ||
           ![_device.name getCString:benchmark->gpu maxLength:sizeof(benchmark->gpu) encoding:NSUTF8StringEncoding] ||
           ![NSProcessInfo.processInfo.operatingSystemVersionString getCString:benchmark->os maxLength:sizeof(benchmark->os) encoding:NSUTF8StringEncoding])return NO;
    }
    for(NSUInteger i=0;i<frames;i++) @autoreleasepool {
        double start=benchmark?CACurrentMediaTime():0.;
        id<MTLCommandBuffer> cmd=[self encode:color delta:i?1./60.:0.];
        double cpu=benchmark?CACurrentMediaTime()-start:0.;
        if(!cmd){report(@"Snapshot encoding failed");return NO;}
        [cmd commit];[cmd waitUntilCompleted];
        if(cmd.status!=MTLCommandBufferStatusCompleted){report(cmd.error.localizedDescription ?: @"Snapshot failed");return NO;}
        if(benchmark) {
            double gpu=cmd.GPUEndTime-cmd.GPUStartTime;
            if(!(cmd.GPUStartTime>0. && gpu>0. && isfinite(gpu))) {
                report(@"GPUの実行時間を取得できません。");return NO;
            }
            benchmark->frames[i]=(AquaMeasurement){cpu*1000.,gpu*1000.,_device.currentAllocatedSize};
        }
        // Read back the identical start frame, outside the timed interval.
        if(i==0 && ![self save:color to:path])return NO;
    }
    return YES;
}
- (BOOL)save:(id<MTLTexture>)color to:(NSString *)path {
    NSUInteger w=color.width,h=color.height;
    NSBitmapImageRep *rep=[[NSBitmapImageRep alloc] initWithBitmapDataPlanes:NULL pixelsWide:w pixelsHigh:h bitsPerSample:8
                      samplesPerPixel:4 hasAlpha:YES isPlanar:NO colorSpaceName:NSCalibratedRGBColorSpace
                      bitmapFormat:0 bytesPerRow:w*4 bitsPerPixel:32];
    uint8_t *data=rep.bitmapData;
    if(!data)return NO;
    [color getBytes:data bytesPerRow:w*4 fromRegion:MTLRegionMake2D(0,0,w,h) mipmapLevel:0];
    for(NSUInteger i=0;i<w*h;i++){uint8_t *p=data+i*4;uint8_t b=p[0];p[0]=p[2];p[2]=b;p[3]=255;}
    NSError *error=nil;
    BOOL ok=[[rep representationUsingType:NSBitmapImageFileTypePNG properties:@{}] writeToFile:path options:NSDataWritingAtomic error:&error];
    if(!ok)report(error.localizedDescription ?: @"PNG write failed");
    return ok;
}
@end

static NSArray<NSString *> *fishNames(void) {
    return @[@"カージナルテトラ", @"ラミーノーズテトラ", @"エンゼルフィッシュ"];
}

// Indexed by the AquaPlant values in gpu.h, also used in scene recordings.
static NSArray<NSString *> *plantNames(void) {
    static NSArray<NSString *> *names;
    if(!names)names=@[@"通常表示", @"スーパーレッド（右手前）", @"ルドウィジア・レペンス（中景の赤と緑）",
                      @"バコパ（黄緑の小葉）", @"エキノドルス（広葉）",
                      @"テネルス（前景の細葉）", @"バリスネリア（奥の帯葉）"];
    return names;
}

@interface Tank : MTKView<MTKViewDelegate,NSMenuItemValidation>
@property(nonatomic,strong) Renderer *renderer;
@property(nonatomic,assign) const AquaScene *scene;
@property(nonatomic) BOOL frozen,smoke;
- (void)updateSubtitle;
- (void)focusFish:(NSMenuItem *)item;
- (void)arrow:(NSMenuItem *)item;
- (void)focusShrimp:(id)sender;
- (void)toggleOutside:(id)sender;
- (void)resetCamera:(id)sender;
- (void)feed:(id)sender;
- (void)feedShrimp:(id)sender;
- (void)toggleMotion:(id)sender;
- (void)toggleLighting:(id)sender;
- (void)toggleSSAO:(id)sender;
- (void)showPlant:(NSMenuItem *)item;
- (void)nextPlant:(id)sender;
- (void)guide:(id)sender;
@end

@implementation Tank {
    CFTimeInterval _lastFrame;
    unsigned _frames, _shownFood, _shownPlant;
    AquaSelection _shownSelection;
    BOOL _shownSSAO, _shownWhite, _shownOutside;
}
- (BOOL)acceptsFirstResponder{return YES;}
- (void)mouseDown:(NSEvent *)event { (void)event;[self.window makeFirstResponder:self]; }
- (void)rightMouseDown:(NSEvent *)event { [self mouseDown:event]; }
- (void)panWithEvent:(NSEvent *)event {
    if(aqua_selection(_scene->state).count || self.bounds.size.height<=0.)return;
    CGFloat height=self.bounds.size.height;
    aqua_pan(_scene->state,-event.deltaX/height,event.deltaY/height);
    if(self.paused)[self draw];
}
- (void)rightMouseDragged:(NSEvent *)event { [self panWithEvent:event]; }
- (void)mouseDragged:(NSEvent *)event {
    if((event.modifierFlags & NSEventModifierFlagShift) && !aqua_selection(_scene->state).count) {
        [self panWithEvent:event];
        return;
    }
    aqua_camera(_scene->state,event.deltaX,event.deltaY,0.,false);
    if(self.paused)[self draw];
}
- (void)scrollWheel:(NSEvent *)event {
    float delta=event.scrollingDeltaY*(event.hasPreciseScrollingDeltas?.18:1.);
    aqua_camera(_scene->state,0.,0.,-delta,false);
    if(self.paused)[self draw];
}
- (void)magnifyWithEvent:(NSEvent *)event {
    aqua_camera(_scene->state,0.,0.,-event.magnification*45.,false);
    if(self.paused)[self draw];
}
- (void)updateSubtitle {
    AquaSelection selected=aqua_selection(_scene->state);
    _shownSelection=selected;
    _shownOutside=aqua_outside(_scene->state);
    _shownSSAO=_renderer.ssaoEnabled;
    _shownWhite=aqua_white_light(_scene->state);
    NSMutableArray<NSString *> *parts=[NSMutableArray array];
    _shownPlant=aqua_plant(_scene->state);
    if(_shownPlant && _shownPlant<plantNames().count)
        [parts addObject:[NSString stringWithFormat:@"水草　%@　P で次へ・Esc で終了",plantNames()[_shownPlant]]];
    if(aqua_recording(_scene->state))[parts addObject:@"記録中　M で目印"];
    if(_shownOutside)[parts addObject:@"水槽の外から　V で戻る"];
    if(selected.count) {
        NSString *name=selected.fishKey?fishNames()[selected.fishKey-1]:@"ヤマトヌマエビ";
        [parts addObject:[NSString stringWithFormat:@"%@　%u / %u",
            name,selected.number,selected.count]];
    }
    _shownFood=aqua_food_count(_scene->state);
    if(_shownFood)[parts addObject:[NSString stringWithFormat:@"残り餌　%u 粒",_shownFood]];
    [parts addObject:_shownWhite?@"白色照明":@"夕方の光"];
    if(_renderer.ssaoEnabled)[parts addObject:@"SSAO オン"];
    if(self.frozen)[parts addObject:@"一時停止"];
    self.window.subtitle=[parts componentsJoinedByString:@"　∙　"];
}
- (void)selectionChanged {
    [self updateSubtitle];
    if(self.paused)[self draw];
}
- (void)focusFish:(NSMenuItem *)item {
    aqua_focus_fish(_scene->state,(uint32_t)item.tag);
    [self selectionChanged];
}
- (void)arrow:(NSMenuItem *)item {
    if(aqua_selection(_scene->state).count) {
        if(item.tag==NSLeftArrowFunctionKey || item.tag==NSRightArrowFunctionKey)
            aqua_step_individual(_scene->state,item.tag==NSRightArrowFunctionKey);
    } else {
        const float step=.015f;
        switch(item.tag) {
            case NSLeftArrowFunctionKey: aqua_pan(_scene->state,-step,0); break;
            case NSRightArrowFunctionKey: aqua_pan(_scene->state,step,0); break;
            case NSUpArrowFunctionKey: aqua_pan(_scene->state,0,step); break;
            case NSDownArrowFunctionKey: aqua_pan(_scene->state,0,-step); break;
        }
    }
    [self selectionChanged];
}
- (void)focusShrimp:(id)sender {
    (void)sender; aqua_focus_shrimp(_scene->state); [self selectionChanged];
}
- (void)toggleOutside:(id)sender {
    (void)sender; aqua_toggle_outside(_scene->state); [self selectionChanged];
}
- (void)resetCamera:(id)sender {
    (void)sender; aqua_camera(_scene->state,0.,0.,0.,true); [self selectionChanged];
}
- (void)feed:(id)sender {
    (void)sender;
    if(!aqua_feed(_scene->state))NSBeep();
    [self updateSubtitle];
    if(self.paused)[self draw];
}
- (void)feedShrimp:(id)sender {
    (void)sender;
    if(!aqua_feed_shrimp(_scene->state))NSBeep();
    [self selectionChanged];
}
- (void)toggleMotion:(id)sender {
    (void)sender; self.frozen=!self.frozen;self.paused=self.frozen;
    _lastFrame=0;
    [self updateSubtitle];
}
- (void)toggleLighting:(id)sender {
    (void)sender;
    aqua_toggle_lighting(_scene->state);
    [self selectionChanged];
}
- (void)toggleSSAO:(id)sender {
    (void)sender;
    aqua_toggle_ssao(_scene->state);
    _renderer.ssaoEnabled=aqua_ssao(_scene->state);
    [self selectionChanged];
}
- (void)showPlant:(NSMenuItem *)item {
    aqua_show_plant(_scene->state,(uint32_t)item.tag);
    [self selectionChanged];
}
- (void)nextPlant:(id)sender {
    (void)sender;
    aqua_show_plant(_scene->state,(aqua_plant(_scene->state)+1)%plantNames().count);
    [self selectionChanged];
}
- (void)keyDown:(NSEvent *)event {
    NSString *s=event.charactersIgnoringModifiers.lowercaseString;
    if([s isEqual:@" "])[self toggleMotion:nil];
    else if([s isEqual:@"p"])[self nextPlant:nil];
    else if(event.keyCode==53 && aqua_plant(_scene->state)){
        aqua_show_plant(_scene->state,AquaNoPlant);
        [self selectionChanged];
    }
    else if([s isEqual:@"l"])[self toggleLighting:nil];
    else if([s isEqual:@"o"])[self toggleSSAO:nil];
    else if([s isEqual:@"m"] && aqua_mark(_scene->state)) {
        self.window.subtitle=@"観察時刻を記録しました";
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW,NSEC_PER_SEC),dispatch_get_main_queue(),^{ [self updateSubtitle]; });
    }
    else if([s isEqual:@"f"])[self feed:nil];
    else if([s isEqual:@"g"])[self feedShrimp:nil];
    else if([s isEqual:@"e"])[self focusShrimp:nil];
    else if([s isEqual:@"v"])[self toggleOutside:nil];
    else if([s isEqual:@"r"])[self resetCamera:nil];
    else [super keyDown:event];
}
- (BOOL)validateMenuItem:(NSMenuItem *)item {
    if(item.action==@selector(arrow:)) {
        BOOL tracking=aqua_selection(_scene->state).count!=0;
        if(item.tag==NSLeftArrowFunctionKey)
            item.title=tracking?@"同じ種類の前の個体":@"視点を左に移動";
        else if(item.tag==NSRightArrowFunctionKey)
            item.title=tracking?@"同じ種類の次の個体":@"視点を右に移動";
        else return !tracking;
    }
    if(item.action==@selector(focusFish:) || item.action==@selector(focusShrimp:)) {
        AquaSelection selected=aqua_selection(_scene->state);
        item.state=selected.count && selected.fishKey==item.tag?NSControlStateValueOn:NSControlStateValueOff;
    }
    if(item.action==@selector(showPlant:))
        item.state=aqua_plant(_scene->state)==item.tag?NSControlStateValueOn:NSControlStateValueOff;
    if(item.action==@selector(toggleOutside:))
        item.title=aqua_outside(_scene->state)?@"水槽内の視点に戻る":@"水槽の外から鑑賞";
    if(item.action==@selector(toggleLighting:))
        item.title=aqua_white_light(_scene->state)?@"夕方の光に切り替える":@"白色照明に切り替える";
    if(item.action==@selector(toggleSSAO:))item.state=_renderer.ssaoEnabled?NSControlStateValueOn:NSControlStateValueOff;
    if(item.action==@selector(toggleMotion:))item.title=self.frozen?@"遊泳を再開":@"遊泳を一時停止";
    return YES;
}
- (void)guide:(id)sender {
    (void)sender;
    NSAlert *panel=[NSAlert new];panel.messageText=@"Igarapé の水槽";
    panel.informativeText=@"カージナルテトラの青い帯、ラミーノーズテトラの赤い吻と縞模様の尾、エンゼルフィッシュの長い腹びれを観察できます。砂地ではヤマトヌマエビが前脚で餌をつまんでいます。\n\nV　水槽の外から鑑賞／元の視点に戻る\nドラッグ　水槽を見回す\n全景・水槽外で Shift＋ドラッグ・右ドラッグ　水景をつかんで移動\n全景・水槽外で矢印キー　視点を上下左右に移動\nスクロール・ピンチ　近づく／離れる\nF　餌をひとつまみ落とす\nG　選んだエビの前に沈下餌を1粒落として接写\nスペース　遊泳を一時停止・再開\nL　白色照明と夕方の光を切り替える\nP　水草ガイドを順に切り替え（Esc で終了）\nO　SSAO オン／オフ\n1・2・3　魚種を選んで接写\nE　ヤマトヌマエビを接写\n←・→　魚やエビを同じ種類の前・次の個体に切り替え\nR　最初の視点に戻る";
    [panel beginSheetModalForWindow:self.window completionHandler:nil];
}
- (void)mtkView:(MTKView *)view drawableSizeWillChange:(CGSize)size {(void)view;(void)size;}
- (void)drawInMTKView:(MTKView *)view {
    @autoreleasepool {
        id<CAMetalDrawable> drawable=view.currentDrawable;
        if(!drawable)return;
        CFTimeInterval now=CACurrentMediaTime();
        double dt=(_lastFrame>0&&!self.frozen)?fmin(now-_lastFrame,.1):0.;
        _lastFrame=now;
        id<MTLCommandBuffer> cmd=[_renderer encode:drawable.texture delta:dt];
        if(!cmd)return;
        AquaSelection selected=aqua_selection(_scene->state);
        if(_shownPlant!=aqua_plant(_scene->state) || _shownFood!=aqua_food_count(_scene->state) || _shownSSAO!=_renderer.ssaoEnabled ||
           _shownOutside!=aqua_outside(_scene->state) || _shownWhite!=aqua_white_light(_scene->state) ||
           _shownSelection.fishKey!=selected.fishKey || _shownSelection.number!=selected.number)[self updateSubtitle];
        [cmd presentDrawable:drawable];
        BOOL check=self.smoke&&++_frames==6;
        [cmd addCompletedHandler:^(id<MTLCommandBuffer> result){
            if(result.status==MTLCommandBufferStatusError){
                report(result.error.localizedDescription);
                if(self.smoke)exit(1);
            }else if(check){
                dispatch_async(dispatch_get_main_queue(),^{[NSApp terminate:nil];});
            }
        }];
        [cmd commit];
    }
}
@end

@interface Host:NSObject<NSApplicationDelegate,NSWindowDelegate>
@property(strong) NSWindow *window;
@property(strong) Tank *tank;
@property(strong) Renderer *renderer;
@property(assign) const AquaScene *scene;
@property BOOL smoke;
@end

@implementation Host
- (void)applicationDidFinishLaunching:(NSNotification *)note {
    (void)note;
    NSRect rect=NSMakeRect(0,0,1120,705);
    NSScreen *screen=NSScreen.mainScreen;
    if(screen){
        CGFloat scale=MIN(1.,MIN(screen.visibleFrame.size.width*.92/rect.size.width,screen.visibleFrame.size.height*.91/rect.size.height));
        rect.size=NSMakeSize(rect.size.width*scale,rect.size.height*scale);
    }
    _window=[[NSWindow alloc] initWithContentRect:rect styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskResizable
        backing:NSBackingStoreBuffered defer:NO];
    _window.title=_renderer.lightweight?@"Igarapé — 軽量版":@"Igarapé";
    _window.minSize=NSMakeSize(540,345);_window.releasedWhenClosed=NO;
    _window.appearance=[NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];_window.delegate=self;
    _tank=[[Tank alloc]initWithFrame:rect device:_renderer.device];
    _tank.scene=_scene;_tank.renderer=_renderer;_tank.smoke=_smoke;
    // MTKView supplies only the drawable, regardless of the scene sample count.
    _tank.colorPixelFormat=colorFormat;
    _tank.depthStencilPixelFormat=MTLPixelFormatInvalid;
    _tank.sampleCount=1;
    _tank.preferredFramesPerSecond=60;
    _tank.delegate=_tank;
    _window.contentView=_tank;
    NSMenu *bar=[NSMenu new],*app=[[NSMenu alloc]initWithTitle:@"Igarapé"],*view=[[NSMenu alloc]initWithTitle:@"表示"];
    NSMenuItem *appItem=[NSMenuItem new],*viewItem=[NSMenuItem new];
    [bar addItem:appItem];[bar addItem:viewItem];appItem.submenu=app;viewItem.submenu=view;
    [app addItemWithTitle:@"Igarapé を終了" action:@selector(terminate:) keyEquivalent:@"q"];
    NSMenuItem *feed=[view addItemWithTitle:@"餌をひとつまみ与える" action:@selector(feed:) keyEquivalent:@"f"];
    feed.keyEquivalentModifierMask=0;feed.target=_tank;
    NSMenuItem *wafer=[view addItemWithTitle:@"選んだエビの前に沈下餌を1粒落として接写" action:@selector(feedShrimp:) keyEquivalent:@"g"];
    wafer.keyEquivalentModifierMask=0;wafer.target=_tank;
    NSMenuItem *lighting=[view addItemWithTitle:@"照明を切り替える" action:@selector(toggleLighting:) keyEquivalent:@"l"];
    lighting.keyEquivalentModifierMask=0;lighting.target=_tank;
    NSMenuItem *ao=[view addItemWithTitle:@"SSAO を有効にする" action:@selector(toggleSSAO:) keyEquivalent:@"o"];
    ao.keyEquivalentModifierMask=0;ao.target=_tank;
    NSMenuItem *pause=[view addItemWithTitle:@"遊泳を一時停止" action:@selector(toggleMotion:) keyEquivalent:@" "];
    pause.keyEquivalentModifierMask=0;pause.target=_tank;
    [view addItem:[NSMenuItem separatorItem]];
    NSMenuItem *guide=[view addItemWithTitle:@"水草ガイド" action:nil keyEquivalent:@""];
    NSMenu *plants=[[NSMenu alloc]initWithTitle:guide.title];
    guide.submenu=plants;
    NSMenuItem *cycle=[plants addItemWithTitle:@"次の水草を表示" action:@selector(nextPlant:) keyEquivalent:@"p"];
    cycle.keyEquivalentModifierMask=0;cycle.target=_tank;
    [plants addItem:[NSMenuItem separatorItem]];
    NSArray<NSString *> *labels=plantNames();
    for(NSUInteger i=0;i<labels.count;i++){
        NSMenuItem *item=[plants addItemWithTitle:labels[i] action:@selector(showPlant:) keyEquivalent:@""];
        item.tag=i;item.target=_tank;
    }
    [view addItem:[NSMenuItem separatorItem]];
    NSMenuItem *outside=[view addItemWithTitle:@"水槽の外から鑑賞" action:@selector(toggleOutside:) keyEquivalent:@"v"];
    outside.keyEquivalentModifierMask=0;outside.target=_tank;
    NSArray<NSString *> *names=fishNames();
    for(NSUInteger i=0;i<names.count;i++) {
        NSString *key=[@(i+1) stringValue];
        NSMenuItem *item=[view addItemWithTitle:[names[i] stringByAppendingString:@"を観察"]
                                         action:@selector(focusFish:) keyEquivalent:key];
        item.tag=(NSInteger)i+1; item.keyEquivalentModifierMask=0; item.target=_tank;
    }
    NSMenuItem *shrimp=[view addItemWithTitle:@"ヤマトヌマエビを観察" action:@selector(focusShrimp:) keyEquivalent:@"e"];
    shrimp.keyEquivalentModifierMask=0;shrimp.target=_tank;
    const unichar arrows[]={NSUpArrowFunctionKey,NSDownArrowFunctionKey,NSLeftArrowFunctionKey,NSRightArrowFunctionKey};
    NSArray<NSString *> *directions=@[@"上",@"下",@"左",@"右"];
    for(NSUInteger i=0;i<directions.count;i++) {
        unichar key=arrows[i];
        NSMenuItem *item=[view addItemWithTitle:[NSString stringWithFormat:@"視点を%@に移動",directions[i]]
                                         action:@selector(arrow:) keyEquivalent:[NSString stringWithCharacters:&key length:1]];
        item.keyEquivalentModifierMask=0; item.tag=key; item.target=_tank;
    }
    NSMenuItem *reset=[view addItemWithTitle:@"最初の視点に戻る" action:@selector(resetCamera:) keyEquivalent:@"r"];
    reset.keyEquivalentModifierMask=0;reset.target=_tank;
    [view addItem:[NSMenuItem separatorItem]];
    NSMenuItem *full=[view addItemWithTitle:@"フルスクリーン" action:@selector(toggleFullScreen:) keyEquivalent:@"f"];
    full.keyEquivalentModifierMask=NSEventModifierFlagControl|NSEventModifierFlagCommand;full.target=_window;
    NSMenuItem *help=[view addItemWithTitle:@"生き物と操作について…" action:@selector(guide:) keyEquivalent:@"?"];help.target=_tank;
    NSApp.mainMenu=bar;
    [_tank updateSubtitle];
    [_window center];[_window makeKeyAndOrderFront:nil];[_window makeFirstResponder:_tank];
    [NSApp activateIgnoringOtherApps:YES];
    if(_smoke)dispatch_after(dispatch_time(DISPATCH_TIME_NOW,15*NSEC_PER_SEC),dispatch_get_main_queue(),^{
        report(@"Timed out waiting for six window frames");exit(1);
    });
}
- (void)applicationWillTerminate:(NSNotification *)note {
    (void)note;
    // NSApplication can exit without returning from run.
    aqua_finish_recording(_scene->state);
}
- (void)windowDidResize:(NSNotification *)note {(void)note;if(_tank.paused)[_tank draw];}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app {(void)app;return YES;}
@end

int aquarium_run(const AquaScene *scene,const char *snapshot,bool smoke,uint32_t samples,bool lightweight,AquaBenchmark *benchmark){
    @autoreleasepool {
        // Explicit sample counts (including the standard benchmarks) override
        // the Finder launch default of the separately packaged trial.
        if(!samples && [[NSBundle.mainBundle objectForInfoDictionaryKey:@"IgarapeLightweight"] boolValue])
            lightweight=true;
        Renderer *renderer=[[Renderer alloc]initWithScene:scene samples:samples
                                               lightweight:lightweight];
        if(!renderer)return 1;
        renderer.ssaoEnabled=aqua_ssao(scene->state);
        if(snapshot)return [renderer snapshot:[NSString stringWithUTF8String:snapshot] benchmark:benchmark]?0:1;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        __attribute__((objc_precise_lifetime)) Host *host=[Host new];
        host.renderer=renderer;host.scene=scene;host.smoke=smoke;NSApp.delegate=host;
        [NSApp run];
        return 0;
    }
}

bool aqua_pixel_diff(const char *before,const char *after,uint64_t *pixels,uint8_t *maxDelta){
    @autoreleasepool {
        NSBitmapImageRep *a=[NSBitmapImageRep imageRepWithContentsOfFile:@(before)];
        NSBitmapImageRep *b=[NSBitmapImageRep imageRepWithContentsOfFile:@(after)];
        if(!a||!b||a.pixelsWide!=b.pixelsWide||a.pixelsHigh!=b.pixelsHigh||a.bitmapFormat!=b.bitmapFormat)return false;
        for(NSBitmapImageRep *image in @[a,b]) {
            if(image.isPlanar||image.bitsPerSample!=8||image.bitsPerPixel!=32||image.samplesPerPixel!=4||
               !image.bitmapData||image.bytesPerRow<4*image.pixelsWide)return false;
        }
        uint64_t count=0;
        uint8_t peak=0;
        for(NSInteger y=0;y<a.pixelsHigh;y++) {
            const uint8_t *left=a.bitmapData+y*a.bytesPerRow,*right=b.bitmapData+y*b.bytesPerRow;
            for(NSInteger x=0;x<a.pixelsWide;x++,left+=4,right+=4) {
                if(!memcmp(left,right,4))continue;
                count++;
                for(int k=0;k<4;k++)peak=MAX(peak,abs(left[k]-right[k]));
            }
        }
        *pixels=count;
        *maxDelta=peak;
        return true;
    }
}
