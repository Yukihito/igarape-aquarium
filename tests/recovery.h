// Only included in the isolated IGARAPE_TEST_RECOVERY build. Intercept the
// factory, not its result: an open Metal encoder cannot simply be abandoned.
static const char *failStage;
static BOOL injected;
static unsigned updates;
static BOOL skipResource(const char *name) {
    if(failStage && !strcmp(failStage,name)){
        injected=YES;
        return YES;
    }
    if(!strcmp(name,"footprints"))updates|=1;
    if(!strcmp(name,"sky"))updates|=2;
    if(!strcmp(name,"bakeRoad"))updates|=4;
    return NO;
}
#define FRAME_RESOURCE(name, ...) (skipResource(name) ? nil : (__VA_ARGS__))

static id<MTLCommandBuffer> exerciseFailure(uint32_t i,CaptureDraw draw,float dt,AquaFrame *frame,bool *cached) {
    const char *stage=getenv("AQUA_FAIL");
    const char *tick=getenv("AQUA_TICK");
    if(!stage || !*stage || i!=(tick?atoi(tick):0))return draw(dt,frame,cached);

    // Optional road caching has a live fallback. Submit that frame normally.
    BOOL optional=!strcmp(stage,"road") || !strcmp(stage,"bakeRoad");
    int attempts=getenv("AQUA_REPEAT")?2:1;
    unsigned discarded=0;
    for(int n=0;n<attempts;n++)@autoreleasepool{
        failStage=stage;
        injected=NO;
        updates=0;
        id<MTLCommandBuffer> cmd=draw(optional?dt:0.f,frame,cached);
        failStage=NULL;
        if(!injected || (cmd!=nil)!=optional){
            NSLog(@"Unexpected result injecting %s at %u",stage,i);
            return nil;
        }
        if(optional)return cmd;
        discarded|=updates;
    }
    updates=0;
    id<MTLCommandBuffer> retry=draw(dt,frame,cached);
    if((updates & discarded)!=discarded){
        NSLog(@"Missing cache updates after %s: %u",stage,discarded & ~updates);
        return nil;
    }
    return retry;
}
