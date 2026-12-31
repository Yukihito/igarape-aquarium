#import <AppKit/AppKit.h>
#import <GameController/GameController.h>
#import "shore_renderer.h"
#import "shore_actions.h"

@interface Shore : NSObject <MTKViewDelegate, NSApplicationDelegate>
@property(nonatomic,strong) ShoreRenderer *renderer;
@property(nonatomic,readonly) void *state;
@property(nonatomic,strong) NSWindow *window;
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

@implementation Shore {
    double _last;
}
- (void *)state { return _renderer.state; }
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
        [_renderer present:drawable delta:_last?fmin(now-_last,0.1):0.];
        _last=now;
    }
}
- (void)toggleDetail:(NSMenuItem *)item {
    if(NSApp.currentEvent.type==NSEventTypeKeyDown && NSApp.currentEvent.isARepeat)return;
    BOOL off=item.tag==1 ? !_renderer.probeOff : !_renderer.microOff;
    if(item.tag==1)_renderer.probeOff=off;
    else _renderer.microOff=off;
    item.state=off?NSControlStateValueOff:NSControlStateValueOn;
}
- (void)toggleBankLight:(NSMenuItem *)item {
    if(NSApp.currentEvent.type==NSEventTypeKeyDown && NSApp.currentEvent.isARepeat)return;
    _renderer.bankOff=!_renderer.bankOff;
    item.state=_renderer.bankOff?NSControlStateValueOff:NSControlStateValueOn;
}
- (void)applicationDidFinishLaunching:(NSNotification *)note {
    GCController.shouldMonitorBackgroundEvents=NO;
    NSRect rect=NSMakeRect(0,0,1152,648);
    _window=[[NSWindow alloc] initWithContentRect:rect styleMask:NSWindowStyleMaskTitled|NSWindowStyleMaskClosable|
        NSWindowStyleMaskMiniaturizable|NSWindowStyleMaskResizable backing:NSBackingStoreBuffered defer:NO];
    _window.title=@"浅瀬　通学路の水たまりにアノマロカリス";
    _window.minSize=NSMakeSize(480,310);
    _window.releasedWhenClosed=NO;
    PathView *view=[[PathView alloc] initWithFrame:rect device:_renderer.device];
    view.shore=self;view.delegate=self;view.colorPixelFormat=_renderer.colorFormat;
    view.preferredFramesPerSecond=60;
    _window.contentView=view;
    [[NSNotificationCenter defaultCenter] addObserver:view selector:@selector(stopWalking:)
        name:NSWindowDidResignKeyNotification object:_window];
    [[NSNotificationCenter defaultCenter] addObserver:view selector:@selector(stopWalking:)
        name:NSApplicationWillResignActiveNotification object:NSApp];
    [[NSNotificationCenter defaultCenter] addObserver:view selector:@selector(stopWalking:)
        name:NSWindowWillCloseNotification object:_window];
    [view syncMode:shore_event(self.state,ShoreClearControls,0,0)];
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
    if([_renderer prepareBankToggle]){
        NSMenuItem *item=[camera addItemWithTitle:@"間接光" action:@selector(toggleBankLight:) keyEquivalent:@"i"];
        item.target=self;item.keyEquivalentModifierMask=0;item.state=NSControlStateValueOn;
    }
    for(NSInteger tag=1;tag<=2;tag++){
        if(tag==1 ? ![_renderer hasProbes] : ![_renderer hasMicro])continue;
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
        ShoreRenderer *renderer=[ShoreRenderer new];
        renderer.state=state;
        if(![renderer prepare:@(shader) vertices:v count:n indices:indices ranges:ranges
                   images:images waterline:line width:width height:height bounce:bounce length:bounceBytes])return 1;
        if(recorder)return [renderer record:recorder directory:@(png)]?0:1;
        if(png)return [renderer save:@(png)]?0:1;
        __attribute__((objc_precise_lifetime)) Shore *shore=[Shore new];
        shore.renderer=renderer;
        [NSApplication sharedApplication];
        [NSApp setActivationPolicy:NSApplicationActivationPolicyRegular];
        NSApp.delegate=shore;
        [NSApp run];
        return 0;
    }
}
