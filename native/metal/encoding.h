#pragma once
#import "../frame.h"
#import "../shore_passes.h"
#import "../shore_history.h"

// Borrowed only during encoding. Never retained by a feature or GPU callback.
typedef struct {
    id<MTLCommandBuffer> cmd;
    FrameFlow *flow;
    FrameStatus *status;
} ShoreEncoding;
