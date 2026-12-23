// Link only into the simulator smoke fixture. Drive the same pointer bridge
// as UIKit without synthesizing private UITouch objects.
#import "SynaView.h"

@interface CounterSmoke : NSObject
@end

@implementation CounterSmoke
+ (void)load {
    [NSNotificationCenter.defaultCenter addObserverForName:UISceneDidActivateNotification
        object:nil queue:NSOperationQueue.mainQueue usingBlock:^(NSNotification *note) {
        UIWindowScene *scene = note.object;
        dispatch_after(dispatch_time(DISPATCH_TIME_NOW, NSEC_PER_SEC), dispatch_get_main_queue(), ^{
            for (UIView *view in scene.keyWindow.rootViewController.view.subviews) {
                if (![view isKindOfClass:SynaView.class]) continue;
                SynaView *surface = (SynaView *)view;

                CGPoint point = CGPointMake(CGRectGetMidX(view.bounds), CGRectGetMidY(view.bounds));
                [surface pointer:0 at:point];
                [surface pointer:1 at:point];
            }
        });
    }];
}
@end
