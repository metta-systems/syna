#import <UIKit/UIKit.h>

@interface SynaView : UIImageView
- (void)setActive:(BOOL)active;
- (void)pointer:(int)phase at:(CGPoint)point;
@end
