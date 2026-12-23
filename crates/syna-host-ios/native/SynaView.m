#import "SynaView.h"
#import <QuartzCore/CAMetalLayer.h>

@interface SynaMetalView : UIView
@end

@implementation SynaMetalView
+ (Class)layerClass { return CAMetalLayer.class; }
@end

extern int syna_ios_metal_tick(int64_t, int, int, float, void *);

extern int64_t syna_ios_create(void);
extern void syna_ios_close(int64_t);
extern void syna_ios_active(int64_t, bool);
extern void syna_ios_touch(int64_t, int, float, float);
extern void syna_ios_scroll(int64_t, float);
extern int syna_ios_tick(int64_t, int, int, float, void *, size_t);
extern void syna_ios_presented(int64_t);

@implementation SynaView {
    int64_t _handle;
    CADisplayLink *_clock;
    NSMutableData *_pixels;
    SynaMetalView *_metal;
}

- (instancetype)initWithFrame:(CGRect)frame {
    if ((self = [super initWithFrame:frame])) {
        self.userInteractionEnabled = YES;
        // UIKit animates the bounds during rotation while frames already use
        // the destination size. Keep pixels at their native scale throughout.
        self.contentMode = UIViewContentModeCenter;
        self.clipsToBounds = YES;
        _handle = syna_ios_create();
        _metal = [[SynaMetalView alloc] initWithFrame:self.bounds];
        _metal.autoresizingMask = UIViewAutoresizingFlexibleWidth | UIViewAutoresizingFlexibleHeight;
        _metal.contentMode = UIViewContentModeCenter;
        _metal.userInteractionEnabled = NO;
        [self addSubview:_metal];
        if ([[NSBundle.mainBundle objectForInfoDictionaryKey:@"SynaVerticalPanScroll"] boolValue]) {
            UIPanGestureRecognizer *pan = [[UIPanGestureRecognizer alloc]
                initWithTarget:self action:@selector(scrollVertically:)];
            pan.maximumNumberOfTouches = 1;
            // Wait for the gesture decision before sending a pointer press.
            pan.delaysTouchesBegan = YES;
            [self addGestureRecognizer:pan];
        }
    }
    return self;
}

- (void)dealloc {
    syna_ios_close(_handle);
}

- (void)didMoveToWindow {
    [super didMoveToWindow];
    if (!self.window) [self setActive:NO];
}

- (void)setActive:(BOOL)active {
    if (active == (_clock != nil)) return;
    syna_ios_active(_handle, active);
    if (active) {
        _clock = [CADisplayLink displayLinkWithTarget:self selector:@selector(drawFrame:)];
        [_clock addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
    } else {
        [_clock invalidate];
        _clock = nil;
    }
}

- (void)drawFrame:(CADisplayLink *)clock {
    CGFloat scale = self.traitCollection.displayScale;
    int width = (int)lround(self.bounds.size.width * scale);
    int height = (int)lround(self.bounds.size.height * scale);
    if (width <= 0 || height <= 0 || (int64_t)width * height > 4096 * 4096) return;
    if (_metal) {
        _metal.contentScaleFactor = scale;
        int status = syna_ios_metal_tick(_handle, width, height, scale, (__bridge void *)_metal.layer);
        if (status == 0) return;
        if (status == 1) {
            syna_ios_presented(_handle);
            return;
        }
        if (status != -2) {
            [self setActive:NO];
            return;
        }
        // Rust has dropped the renderer. Retry this scene on the same window.
        [_metal removeFromSuperview];
        _metal = nil;
    }
    NSUInteger length = (NSUInteger)width * height * 4;
    if (_pixels.length != length) _pixels = [NSMutableData dataWithLength:length];
    int status = syna_ios_tick(_handle, width, height, scale, _pixels.mutableBytes, length);
    if (status == 0) return;
    if (status != 1) {
        if (status < 0) NSLog(@"Syna CPU frame rejected");
        [self setActive:NO];
        return;
    }

    // UIKit may retain a previous frame after the next Rust tick.
    CGDataProviderRef data = CGDataProviderCreateWithCFData((__bridge CFDataRef)[_pixels copy]);
    CGColorSpaceRef space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
    CGImageRef image = CGImageCreate(width, height, 8, 32, width * 4, space,
        kCGBitmapByteOrder32Big | (CGBitmapInfo)kCGImageAlphaPremultipliedLast, data, NULL, false,
        kCGRenderingIntentDefault);
    if (image) {
        self.image = [UIImage imageWithCGImage:image scale:scale orientation:UIImageOrientationUp];
        CGImageRelease(image);
        syna_ios_presented(_handle);
    }
    CGColorSpaceRelease(space);
    CGDataProviderRelease(data);
}

- (BOOL)gestureRecognizerShouldBegin:(UIGestureRecognizer *)gesture {
    if ([gesture isKindOfClass:UIPanGestureRecognizer.class]) {
        CGPoint velocity = [(UIPanGestureRecognizer *)gesture velocityInView:self];
        return fabs(velocity.y) > fabs(velocity.x);
    }
    return [super gestureRecognizerShouldBegin:gesture];
}

- (void)scrollVertically:(UIPanGestureRecognizer *)pan {
    if (pan.state == UIGestureRecognizerStateCancelled) return;
    CGFloat delta = [pan translationInView:self].y;
    [pan setTranslation:CGPointZero inView:self];
    syna_ios_scroll(_handle, delta);
}

- (void)pointer:(int)phase at:(CGPoint)point {
    syna_ios_touch(_handle, phase, point.x, point.y);
}

- (void)touchesBegan:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [self pointer:0 at:[touches.anyObject locationInView:self]];
}

- (void)touchesMoved:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [self pointer:2 at:[touches.anyObject locationInView:self]];
}

- (void)touchesEnded:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [self pointer:1 at:[touches.anyObject locationInView:self]];
}

- (void)touchesCancelled:(NSSet<UITouch *> *)touches withEvent:(UIEvent *)event {
    [self pointer:3 at:[touches.anyObject locationInView:self]];
}
@end
