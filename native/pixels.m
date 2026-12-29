#import <AppKit/AppKit.h>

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
