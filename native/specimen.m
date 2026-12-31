#import <AppKit/AppKit.h>
#import <MetalKit/MetalKit.h>
#import "capture.h"

enum { Light=7, Paper, Play, Reset, Rotate, Pan, Zoom, Center, Step, Feed, Species, Crossing, Guard };
static const MTLPixelFormat screen=MTLPixelFormatBGRA8Unorm;
static const MTLPixelFormat depth=MTLPixelFormatDepth32Float;

@interface SpecimenView : MTKView <MTKViewDelegate,NSApplicationDelegate> {
    void *state;
    id<MTLCommandQueue> queue;
    id<MTLBuffer> vertices,indices;
    NSUInteger opaqueEnd,end;
    id<MTLTexture> pigment,shadow,colorMS,depthMS;
    id<MTLRenderPipelineState> backdrop,solid,film,cast;
    id<MTLDepthStencilState> writeDepth,readDepth;
    CFTimeInterval previous;
    FrameStatus _status;
    BOOL _retryPending;
    NSWindow *panel;
    NSStackView *tools,*caption;
    NSTextField *nameLabel,*latin,*hint;
    NSButton *playButton,*tailButton,*headButton,*sceneButton,*guardButton;
    NSSegmentedControl *species;
    NSPoint last;
}
@end

@implementation SpecimenView
- (id<MTLRenderPipelineState>)pipeline:(id<MTLLibrary>)library vertex:(NSString *)vs
                              fragment:(NSString *)fs blend:(BOOL)blend audit:(BOOL)audit {
    MTLRenderPipelineDescriptor *p=[MTLRenderPipelineDescriptor new];
    p.vertexFunction=[library newFunctionWithName:vs];
    p.depthAttachmentPixelFormat=depth;
    if(fs){
        p.fragmentFunction=[library newFunctionWithName:fs];
        p.rasterSampleCount=4;
        MTLRenderPipelineColorAttachmentDescriptor *c=p.colorAttachments[0];
        c.pixelFormat=screen;
        c.blendingEnabled=blend;
        c.sourceRGBBlendFactor=MTLBlendFactorSourceAlpha;
        c.destinationRGBBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
        c.sourceAlphaBlendFactor=MTLBlendFactorOne;
        c.destinationAlphaBlendFactor=MTLBlendFactorOneMinusSourceAlpha;
    }
    if(!p.vertexFunction || (fs && !p.fragmentFunction)){NSLog(@"Missing Metal function %@ / %@",vs,fs);return nil;}
    NSError *error=nil;
    double start=audit?CACurrentMediaTime():0;
    id<MTLRenderPipelineState> result=[self.device newRenderPipelineStateWithDescriptor:p error:&error];
    if(audit)printf("render,%s,%s,%.4f\n",vs.UTF8String,fs.UTF8String?:"depth",(CACurrentMediaTime()-start)*1000.);
    if(!result)NSLog(@"%@",error);
    return result;
}
- (id<MTLTexture>)attachment:(MTLPixelFormat)format width:(NSUInteger)w height:(NSUInteger)h samples:(NSUInteger)s {
    MTLTextureDescriptor *d=[MTLTextureDescriptor texture2DDescriptorWithPixelFormat:format width:w height:h mipmapped:NO];
    d.usage=MTLTextureUsageRenderTarget;
    d.storageMode=MTLStorageModePrivate;
    if(s>1){
        d.textureType=MTLTextureType2DMultisample;
        d.sampleCount=s;
    }else if(format==depth)d.usage|=MTLTextureUsageShaderRead;
    else d.storageMode=MTLStorageModeShared;
    return [self.device newTextureWithDescriptor:d];
}
- (BOOL)buildPipelines:(const char *)shader audit:(BOOL)audit {
    NSError *error=nil;
    double start=audit?CACurrentMediaTime():0;
    id<MTLLibrary> library=[self.device newLibraryWithSource:@(shader) options:nil error:&error];
    if(!library){NSLog(@"%@",error);return NO;}
    if(audit)printf("library,specimen,%.4f\n",(CACurrentMediaTime()-start)*1000.);
    backdrop=[self pipeline:library vertex:@"fullScreen" fragment:@"specimenBackdrop" blend:NO audit:audit];
    cast=[self pipeline:library vertex:@"specimenShadow" fragment:nil blend:NO audit:audit];
    solid=[self pipeline:library vertex:@"specimenVertex" fragment:@"specimenFragment" blend:NO audit:audit];
    film=[self pipeline:library vertex:@"specimenVertex" fragment:@"specimenFragment" blend:YES audit:audit];
    return backdrop && cast && solid && film;
}
- (BOOL)prepare:(void *)context shader:(const char *)shader vertices:(const AquaVertex *)v
          bytes:(size_t)len indices:(const uint32_t *)ix opaque:(size_t)split count:(size_t)count
        texture:(const AquaPng *)png {
    state=context;opaqueEnd=split;end=count;
    self.paused=YES;
    self.enableSetNeedsDisplay=YES;
    self.colorPixelFormat=screen;
    queue=[self.device newCommandQueue];
    vertices=[self.device newBufferWithBytes:v length:len options:MTLResourceStorageModeShared];
    indices=[self.device newBufferWithBytes:ix length:count*sizeof(uint32_t) options:MTLResourceStorageModeShared];
    NSError *error=nil;
    MTKTextureLoader *loader=[[MTKTextureLoader alloc] initWithDevice:self.device];
    pigment=[loader newTextureWithData:[NSData dataWithBytes:png->data length:png->len]
        options:@{MTKTextureLoaderOptionSRGB:@NO,MTKTextureLoaderOptionGenerateMipmaps:@YES} error:&error];
    if(!pigment){NSLog(@"%@",error);return NO;}
    if(![self buildPipelines:shader audit:NO])return NO;
    shadow=[self attachment:depth width:2048 height:2048 samples:1];
    MTLDepthStencilDescriptor *d=[MTLDepthStencilDescriptor new];
    d.depthCompareFunction=MTLCompareFunctionLessEqual;
    d.depthWriteEnabled=YES;
    writeDepth=[self.device newDepthStencilStateWithDescriptor:d];
    d.depthWriteEnabled=NO;
    readDepth=[self.device newDepthStencilStateWithDescriptor:d];
    return queue && vertices && indices && backdrop && cast && solid && film && shadow && writeDepth && readDepth;
}
- (id<MTLCommandBuffer>)render:(id<MTLTexture>)target delta:(float)dt capture:(AquaFrame *)out {
    _status.stage="target";
    id<MTLCommandBuffer> cmd=[self encode:target delta:dt capture:out];
    frameResult(&_status,@"標本室",target,cmd!=nil);
    return cmd;
}
- (id<MTLCommandBuffer>)encode:(id<MTLTexture>)target delta:(float)dt capture:(AquaFrame *)out {
    NSUInteger w=target.width,h=target.height;
    if(!w || !h)return nil;
    if(colorMS.width!=w || colorMS.height!=h || !depthMS){
        colorMS=nil;
        depthMS=nil;
        id<MTLTexture> color=FRAME_STAGE(_status,"colorMS",[self attachment:screen width:w height:h samples:4]);
        if(!color)return nil;
        id<MTLTexture> z=FRAME_STAGE(_status,"depthMS",[self attachment:depth width:w height:h samples:4]);
        if(!z)return nil;
        colorMS=color;
        depthMS=z;
    }
    id<MTLCommandBuffer> cmd=FRAME_STAGE(_status,"command",[queue commandBuffer]);
    if(!cmd)return nil;
    AquaModelDraw draw;
    _status.stage="specimen_frame";
    if(!specimen_frame(state,dt,(float)w/h,&draw,sizeof(draw)))return nil;
    if(out)*out=draw.frame;
    for(int pass=0;pass<2;pass++){
        MTLRenderPassDescriptor *p=[MTLRenderPassDescriptor renderPassDescriptor];
        p.depthAttachment.texture=pass ? depthMS : shadow;
        p.depthAttachment.clearDepth=1.;
        p.depthAttachment.loadAction=MTLLoadActionClear;
        p.depthAttachment.storeAction=pass ? MTLStoreActionDontCare : MTLStoreActionStore;
        if(pass){
            p.colorAttachments[0].texture=colorMS;
            p.colorAttachments[0].resolveTexture=target;
            p.colorAttachments[0].loadAction=MTLLoadActionDontCare;
            p.colorAttachments[0].storeAction=MTLStoreActionMultisampleResolve;
        }
        id<MTLRenderCommandEncoder> e=FRAME_STAGE(_status,(pass?"specimen":"shadow"),[cmd renderCommandEncoderWithDescriptor:p]);
        if(!e)return nil;
        [e setVertexBuffer:vertices offset:0 atIndex:0];
        [e setVertexBytes:&draw.frame length:sizeof(draw.frame) atIndex:1];
        [e setVertexBytes:draw.poses length:sizeof(draw.poses) atIndex:2];
        [e setVertexBytes:&draw.feet length:sizeof(draw.feet) atIndex:4];
        [e setVertexBytes:&draw.plates length:sizeof(draw.plates) atIndex:5];
        if(pass){
            [e setFragmentBytes:&draw.frame length:sizeof(draw.frame) atIndex:1];
            [e setRenderPipelineState:backdrop];
            [e drawPrimitives:MTLPrimitiveTypeTriangle vertexStart:0 vertexCount:3];
            [e setFragmentTexture:pigment atIndex:0];
            [e setFragmentTexture:shadow atIndex:1];
        }
        [e setRenderPipelineState:pass ? solid : cast];
        [e setDepthStencilState:writeDepth];
        [e drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:opaqueEnd indexType:MTLIndexTypeUInt32
            indexBuffer:indices indexBufferOffset:0];
        if(pass){
            [e setRenderPipelineState:film];
            [e setDepthStencilState:readDepth];
            [e drawIndexedPrimitives:MTLPrimitiveTypeTriangle indexCount:end-opaqueEnd indexType:MTLIndexTypeUInt32
                indexBuffer:indices indexBufferOffset:opaqueEnd*sizeof(uint32_t)];
        }
        [e endEncoding];
    }
    return cmd;
}
- (void)mtkView:(MTKView *)view drawableSizeWillChange:(CGSize)size { [self setNeedsDisplay:YES]; }
// A stationary specimen normally draws only when the user changes something.
- (void)retryIfPaused {
    if(!self.paused || _retryPending)return;
    _retryPending=YES;
    __weak SpecimenView *weakSelf=self;
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW,NSEC_PER_SEC/4),dispatch_get_main_queue(),^{
        SpecimenView *view=weakSelf;
        if(!view)return;
        view->_retryPending=NO;
        if(view.window && view.paused)[view setNeedsDisplay:YES];
    });
}
- (void)drawInMTKView:(MTKView *)view {
    @autoreleasepool {
        id<CAMetalDrawable> drawable=view.currentDrawable;
        if(!drawable){[self retryIfPaused];return;}
        CFTimeInterval now=CACurrentMediaTime();
        float dt=previous ? now-previous : 0.;
        previous=now;
        id<MTLCommandBuffer> cmd=[self render:drawable.texture delta:dt capture:NULL];
        if(!cmd){[self retryIfPaused];return;}
        [cmd addCompletedHandler:^(id<MTLCommandBuffer> done){
            if(done.status!=MTLCommandBufferStatusError)return;
            NSLog(@"標本室 GPU 描画失敗 %@",done.error);
            dispatch_async(dispatch_get_main_queue(),^{[self retryIfPaused];});
        }];
        [cmd presentDrawable:drawable];
        [cmd commit];
    }
}
- (BOOL)record:(void *)recorder directory:(NSString *)dir {
    id<MTLTexture> target=[self attachment:screen width:1600 height:1000 samples:1];
    return captureFrames(recorder,state,dir,target,4,0,
        ^id<MTLCommandBuffer>(float dt,AquaFrame *frame,bool *cached){
            (void)cached;
            return [self render:target delta:dt capture:frame];
        });
}
- (BOOL)save:(NSString *)path {
    NSUInteger w=1600,h=1000;
    id<MTLTexture> target=[self attachment:screen width:w height:h samples:1];
    id<MTLCommandBuffer> cmd=[self render:target delta:0. capture:NULL];
    if(!cmd)return NO;
    [cmd commit];[cmd waitUntilCompleted];
    if(cmd.status!=MTLCommandBufferStatusCompleted){NSLog(@"%@",cmd.error);return NO;}
    return saveCapture(target,path);
}

- (void)appearanceForPaper {
    const BOOL ivory=specimen_ivory(state);
    nameLabel.textColor=[NSColor colorWithWhite:ivory ? .14 : .95 alpha:1];
    latin.textColor=ivory ? [NSColor colorWithRed:.25 green:.31 blue:.33 alpha:1]
                         : [NSColor colorWithRed:.68 green:.77 blue:.8 alpha:1];
    hint.textColor=[NSColor colorWithWhite:ivory ? .24 : .82 alpha:1];
    panel.appearance=[NSAppearance appearanceNamed:ivory ? NSAppearanceNameAqua : NSAppearanceNameDarkAqua];
}
- (void)displaySpecies {
    NSUInteger i=specimen_species(state);
    species.selectedSegment=i;
    guardButton.hidden=i!=2;
    sceneButton.title=i==2 ? @"小石" : @"捕食";
    sceneButton.tag=i==2 ? Crossing : Feed;
    sceneButton.toolTip=i==2 ? @"9　三葉虫が小石を越える様子を側面から繰り返す" : @"7　アノマロカリスの捕食を腹側からスローで繰り返す";
    nameLabel.stringValue=[species labelForSegment:i];
    latin.stringValue=@[@"Anomalocaris canadensis",@"Pikaia gracilens",@"Olenoides serratus"][i];
    panel.title=[@"標本室 — " stringByAppendingString:nameLabel.stringValue];
    tailButton.title=i==0 ? @"尾扇" : @"尾部";
    tailButton.toolTip=i==0 ? @"3　尾扇に寄る" : @"3　尾部に寄る";
    headButton.toolTip=@[@"2　複眼と前部付属肢に寄る",@"2　頭部と鰓に寄る",@"2　頭部と複眼に寄る"][i];
    [self appearanceForPaper];
}
- (void)makeControls {
    species=[NSSegmentedControl segmentedControlWithLabels:@[@"アノマロカリス",@"ピカイア",@"三葉虫"]
        trackingMode:NSSegmentSwitchTrackingSelectOne target:self action:@selector(changeSpecies:)];
    species.toolTip=@"8　標本を切り替える";
    nameLabel=[NSTextField labelWithString:@"アノマロカリス"];
    nameLabel.font=[NSFont systemFontOfSize:22 weight:NSFontWeightMedium];
    latin=[NSTextField labelWithString:@"Anomalocaris canadensis"];
    latin.font=[NSFont fontWithName:@"Georgia-Italic" size:15] ?: [NSFont systemFontOfSize:15];
    caption=[NSStackView stackViewWithViews:@[nameLabel,latin]];
    caption.orientation=NSUserInterfaceLayoutOrientationVertical;
    caption.alignment=NSLayoutAttributeLeading;
    caption.spacing=3;
    hint=[NSTextField labelWithString:@"ドラッグで回転　　⇧ ＋ ドラッグで移動　　スクロールで拡大縮小　　ダブルクリックで注目　　H で表示切替"];
    hint.font=[NSFont systemFontOfSize:12];
    tools=[NSStackView new];
    tools.orientation=NSUserInterfaceLayoutOrientationHorizontal;
    tools.alignment=NSLayoutAttributeCenterY;
    tools.spacing=3;
    tools.edgeInsets=NSEdgeInsetsMake(7,10,7,10);
    tools.wantsLayer=YES;
    tools.layer.backgroundColor=[NSColor colorWithRed:.105 green:.122 blue:.142 alpha:.94].CGColor;
    tools.layer.borderColor=[NSColor colorWithWhite:1 alpha:.17].CGColor;
    tools.layer.borderWidth=1;
    tools.layer.cornerRadius=14;
    tools.appearance=[NSAppearance appearanceNamed:NSAppearanceNameDarkAqua];
    NSArray *titles=@[@"全身",@"頭部",@"尾扇",@"背面",@"側面",@"腹面",@"照明",@"背景",@"再生",@"リセット",@"捕食",@"警戒"];
    NSArray *tips=@[@"1　全身を斜めから見る",@"2　複眼と前部付属肢に寄る",@"3　尾扇に寄る",
        @"4　真上から見る",@"5　真横から見る",@"6　真下から見る",@"L　照明を切り替える（斜め・横・正面・逆光）",
        @"B　背景の明暗を切り替える",@"Space　動きの再生と一時停止　／　.　コマ送り",@"R　静止した標本と初期の表示に戻す",@"7　アノマロカリスの捕食を腹側からスローで繰り返す",@"0　水底を探り、刺激に身を縮めてから再び歩く様子を繰り返す"];
    for(NSInteger n=1;n<=12;n++){
        if(n==4 || n==7 || n==9){
            NSBox *line=[NSBox new];
            line.boxType=NSBoxSeparator;
            [line.heightAnchor constraintEqualToConstant:18].active=YES;
            [line.widthAnchor constraintEqualToConstant:1].active=YES;
            [tools addArrangedSubview:line];
        }
        NSButton *b=[NSButton buttonWithTitle:titles[n-1] target:self action:@selector(choose:)];
        b.tag=n==11 ? Feed : n;b.toolTip=tips[n-1];
        b.bordered=NO;
        b.bezelStyle=NSBezelStyleRegularSquare;
        b.font=[NSFont systemFontOfSize:13 weight:NSFontWeightMedium];
        b.contentTintColor=n==Play ? [NSColor colorWithRed:.55 green:.88 blue:.84 alpha:1] : NSColor.whiteColor;
        [b.widthAnchor constraintEqualToConstant:n==Play || n==Reset ? 72 : 52].active=YES;
        [b.heightAnchor constraintEqualToConstant:30].active=YES;
        [tools addArrangedSubview:b];
        if(n==Play)playButton=b;
        if(n==11)sceneButton=b;
        if(n==12){guardButton=b;b.tag=Guard;}
        if(n==2)headButton=b;
        if(n==3)tailButton=b;
    }
    for(NSView *overlay in @[tools,hint,caption,species]){
        overlay.translatesAutoresizingMaskIntoConstraints=NO;
        [self addSubview:overlay];
    }
    [NSLayoutConstraint activateConstraints:@[
        [species.trailingAnchor constraintEqualToAnchor:self.trailingAnchor constant:-32],
        [species.topAnchor constraintEqualToAnchor:caption.topAnchor],
        [caption.leadingAnchor constraintEqualToAnchor:self.leadingAnchor constant:32],
        [caption.topAnchor constraintEqualToAnchor:self.topAnchor constant:46],
        [hint.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [hint.bottomAnchor constraintEqualToAnchor:self.bottomAnchor constant:-16],
        [tools.centerXAnchor constraintEqualToAnchor:self.centerXAnchor],
        [tools.bottomAnchor constraintEqualToAnchor:hint.topAnchor constant:-13]
    ]];
}
- (void)applicationDidFinishLaunching:(NSNotification *)notification {
    NSMenu *menu=[NSMenu new];
    NSMenu *appMenu=[NSMenu new];
    [menu addItemWithTitle:@"" action:NULL keyEquivalent:@""].submenu=appMenu;
    [appMenu addItemWithTitle:@"標本室を隠す" action:@selector(hide:) keyEquivalent:@"h"];
    [appMenu addItemWithTitle:@"標本室を終了" action:@selector(terminate:) keyEquivalent:@"q"];
    NSMenu *windowMenu=[[NSMenu alloc] initWithTitle:@"ウインドウ"];
    [menu addItemWithTitle:@"" action:NULL keyEquivalent:@""].submenu=windowMenu;
    [windowMenu addItemWithTitle:@"閉じる" action:@selector(performClose:) keyEquivalent:@"w"];
    [windowMenu addItemWithTitle:@"しまう" action:@selector(performMiniaturize:) keyEquivalent:@"m"];
    NSApp.mainMenu=menu;
    NSApp.windowsMenu=windowMenu;
    panel=[[NSWindow alloc] initWithContentRect:self.bounds styleMask:NSWindowStyleMaskTitled |
        NSWindowStyleMaskClosable | NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable |
        NSWindowStyleMaskFullSizeContentView backing:NSBackingStoreBuffered defer:NO];
    panel.title=@"標本室 — アノマロカリス";
    panel.titleVisibility=NSWindowTitleHidden;
    panel.titlebarAppearsTransparent=YES;
    panel.releasedWhenClosed=NO;
    panel.minSize=NSMakeSize(760,520);
    panel.contentView=self;
    [self makeControls];
    [self displaySpecies];
    self.delegate=self;
    [self sendAction:0 x:0 y:0 z:0];
    [panel center];
    [panel makeKeyAndOrderFront:nil];
    [panel makeFirstResponder:self];
    [NSApp activateIgnoringOtherApps:YES];
    [self setNeedsDisplay:YES];
}
- (BOOL)applicationShouldTerminateAfterLastWindowClosed:(NSApplication *)app { return YES; }
- (BOOL)acceptsFirstResponder { return YES; }
- (void)sendAction:(int)action x:(float)x y:(float)y z:(float)z {
    if(self.bounds.size.height<=0)return;
    BOOL playing=specimen_event(state,action,x,y,z,self.bounds.size.width/self.bounds.size.height);
    if(action==Feed || action==Species)[self displaySpecies];
    else if(action==Reset || action==Paper)[self appearanceForPaper];
    if(playing==self.paused){
        previous=0;
        self.paused=!playing;
        self.enableSetNeedsDisplay=!playing;
        playButton.title=playing ? @"一時停止" : @"再生";
    }
    [self setNeedsDisplay:YES];
}
- (void)changeSpecies:(NSSegmentedControl *)sender {
    if(sender.selectedSegment>=0 && sender.selectedSegment!=specimen_species(state)){
        [self sendAction:Species x:sender.selectedSegment y:0 z:0];
    }
    [panel makeFirstResponder:self];
}
- (void)choose:(NSButton *)sender {
    [self sendAction:(int)sender.tag x:0 y:0 z:0];
    [panel makeFirstResponder:self];
}
- (void)keyDown:(NSEvent *)event {
    NSString *key=event.charactersIgnoringModifiers.lowercaseString;
    if([key isEqual:@"h"]){
        species.hidden=tools.hidden=hint.hidden=caption.hidden=!tools.hidden;
        return;
    }
    NSArray *keys=@[@"1",@"2",@"3",@"4",@"5",@"6",@"l",@"b",@" ",@"r"];
    NSUInteger index=[keys indexOfObject:key];
    if(index!=NSNotFound){
        if(!event.isARepeat)[self sendAction:(int)index+1 x:0 y:0 z:0];
    }else if([key isEqual:@"7"] || [key isEqual:@"8"]){
        if(event.isARepeat)return;
        if([key isEqual:@"7"])[self sendAction:Feed x:0 y:0 z:0];
        else [self sendAction:Species x:(species.selectedSegment+1)%species.segmentCount y:0 z:0];
    }
    else if([key isEqual:@"0"] && !event.isARepeat)[self sendAction:Guard x:0 y:0 z:0];
    else if([key isEqual:@"9"] && !event.isARepeat)[self sendAction:Crossing x:0 y:0 z:0];
    else if([key isEqual:@"."])[self sendAction:Step x:0 y:0 z:0];
    else if([key isEqual:@"="] || [key isEqual:@"+"] || [key isEqual:@"-"])
        [self sendAction:Zoom x:0 y:0 z:[key isEqual:@"-"] ? -.14 : .14];
    else if([key isEqual:@"q"] || [key isEqual:@"e"])
        [self sendAction:Rotate x:0 y:0 z:[key isEqual:@"q"] ? .06 : -.06];
    else [super keyDown:event];
}
- (NSPoint)point:(NSEvent *)event {
    NSPoint p=[self convertPoint:event.locationInWindow fromView:nil];
    CGFloat scale=2./MAX(1.,NSHeight(self.bounds));
    return NSMakePoint((p.x-NSMidX(self.bounds))*scale,(p.y-NSMidY(self.bounds))*scale*(self.isFlipped ? -1 : 1));
}
- (void)mouseDown:(NSEvent *)event {
    [panel makeFirstResponder:self];
    last=[self point:event];
    if(event.clickCount==2)[self sendAction:Center x:last.x y:last.y z:0];
}
- (void)rightMouseDown:(NSEvent *)event {last=[self point:event];}
- (void)otherMouseDown:(NSEvent *)event {last=[self point:event];}
- (void)mouseDragged:(NSEvent *)event {
    NSPoint p=[self point:event];
    CGFloat dx=p.x-last.x,dy=p.y-last.y;
    last=p;
    if(event.buttonNumber || (event.modifierFlags & NSEventModifierFlagShift))
        [self sendAction:Pan x:dx y:dy z:0];
    else if(event.modifierFlags & NSEventModifierFlagOption)
        [self sendAction:Rotate x:0 y:0 z:dx*2.];
    else [self sendAction:Rotate x:dx*1.65 y:dy*1.65 z:0];
}
- (void)rightMouseDragged:(NSEvent *)event {[self mouseDragged:event];}
- (void)otherMouseDragged:(NSEvent *)event {[self mouseDragged:event];}
- (void)scrollWheel:(NSEvent *)event {
    NSPoint p=[self point:event];
    [self sendAction:Zoom x:p.x y:p.y z:event.scrollingDeltaY*(event.hasPreciseScrollingDeltas ? .006 : .105)];
}
- (void)magnifyWithEvent:(NSEvent *)event {
    NSPoint p=[self point:event];
    [self sendAction:Zoom x:p.x y:p.y z:event.magnification];
}
- (void)rotateWithEvent:(NSEvent *)event {
    [self sendAction:Rotate x:0 y:0 z:event.rotation*M_PI/180.];
}
@end

int specimen_run(void *context,const char *shader,const AquaVertex *v,size_t len,
        const uint32_t *ix,const AquaShoreRanges *ranges,const AquaPng *png,const char *path,void *recorder){
    @autoreleasepool {
        [NSApplication sharedApplication];
        id<MTLDevice> device=MTLCreateSystemDefaultDevice();
        if(!device){NSLog(@"Metal is unavailable");return 1;}
        __attribute__((objc_precise_lifetime)) SpecimenView *view=
            [[SpecimenView alloc] initWithFrame:NSMakeRect(0,0,1160,760) device:device];
        if(![view prepare:context shader:shader vertices:v bytes:len indices:ix opaque:ranges->translucentStart
            count:ranges->end texture:png])return 1;
        if(recorder)return [view record:recorder directory:@(path)]?0:1;
        if(path)return [view save:@(path)] ? 0 : 1;
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        NSApp.delegate=view;
        [NSApp run];
        return 0;
    }
}

// Only offline checks and exports wait for a readback. No view or drawable.
bool specimen_landmarks(const char *source, const AquaModelDraw *model, const AquaVertex *points,
                        size_t count, float *out, size_t floats) {
    if (!source || !model || !points || !out || !count ||
        count > 4*1024*1024 || floats != count*6) return false;
    @autoreleasepool {
        id<MTLDevice> device = MTLCreateSystemDefaultDevice();
        NSError *error = nil;
        id<MTLLibrary> lib = [device newLibraryWithSource:@(source) options:nil error:&error];
        id<MTLFunction> fn = [lib newFunctionWithName:@"specimenLandmarks"];
        id<MTLComputePipelineState> pipeline =
            fn ? [device newComputePipelineStateWithFunction:fn error:&error] : nil;
        if (!pipeline) {
            NSLog(@"specimenLandmarks unavailable on %@: %@", device, error);
            return false;
        }
        size_t bytes = floats*sizeof(float);
        id<MTLBuffer> input = [device newBufferWithBytes:points length:count*sizeof(AquaVertex)
                                               options:MTLResourceStorageModeShared];
        id<MTLBuffer> buffer = [device newBufferWithLength:bytes options:MTLResourceStorageModeShared];
        id<MTLCommandQueue> queue = [device newCommandQueue];
        id<MTLCommandBuffer> cmd = [queue commandBuffer];
        id<MTLComputeCommandEncoder> enc = [cmd computeCommandEncoder];
        if (!input || !buffer || !enc) return false;
        [enc setComputePipelineState:pipeline];
        [enc setBuffer:input offset:0 atIndex:0];
        [enc setBytes:&model->frame length:sizeof(model->frame) atIndex:1];
        [enc setBytes:model->poses length:sizeof(model->poses) atIndex:2];
        [enc setBuffer:buffer offset:0 atIndex:3];
        [enc setBytes:&model->feet length:sizeof(model->feet) atIndex:4];
        [enc setBytes:&model->plates length:sizeof(model->plates) atIndex:5];
        [enc dispatchThreads:MTLSizeMake(count,1,1)
          threadsPerThreadgroup:MTLSizeMake(MIN(pipeline.maxTotalThreadsPerThreadgroup,128),1,1)];
        [enc endEncoding];
        [cmd commit];
        [cmd waitUntilCompleted];
        if (cmd.status != MTLCommandBufferStatusCompleted) {
            NSLog(@"specimenLandmarks failed: %@", cmd.error);
            return false;
        }
        memcpy(out, buffer.contents, bytes);
        return true;
    }
}

int specimen_check_shaders(const char *source) {
    @autoreleasepool {
        id<MTLDevice> device=MTLCreateSystemDefaultDevice();
        if(!device)return 1;
        SpecimenView *view=[[SpecimenView alloc] initWithFrame:NSZeroRect device:device];
        if(![view buildPipelines:source audit:YES])return 1;
        puts("OK,specimen");
        return 0;
    }
}
