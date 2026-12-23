#import "SynaView.h"

@interface SynaScene : UIResponder <UIWindowSceneDelegate>
@property(nonatomic, strong) UIWindow *window;
@property(nonatomic, strong) SynaView *surface;
@end

@implementation SynaScene
- (void)scene:(UIScene *)scene willConnectToSession:(UISceneSession *)session
      options:(UISceneConnectionOptions *)options {
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)scene];
    UIViewController *controller = [UIViewController new];
    self.window.rootViewController = controller;
    self.surface = [[SynaView alloc] initWithFrame:CGRectZero];
    self.surface.translatesAutoresizingMaskIntoConstraints = NO;
    [controller.view addSubview:self.surface];
    UILayoutGuide *safe = controller.view.safeAreaLayoutGuide;
    [NSLayoutConstraint activateConstraints:@[
        [self.surface.topAnchor constraintEqualToAnchor:safe.topAnchor],
        [self.surface.bottomAnchor constraintEqualToAnchor:safe.bottomAnchor],
        [self.surface.leadingAnchor constraintEqualToAnchor:safe.leadingAnchor],
        [self.surface.trailingAnchor constraintEqualToAnchor:safe.trailingAnchor]
    ]];
    [self.window makeKeyAndVisible];
}

- (void)sceneDidBecomeActive:(UIScene *)scene { [self.surface setActive:YES]; }
- (void)sceneWillResignActive:(UIScene *)scene { [self.surface setActive:NO]; }
- (void)sceneDidDisconnect:(UIScene *)scene { [self.surface setActive:NO]; }
@end

@interface SynaApp : UIResponder <UIApplicationDelegate>
@end

@implementation SynaApp
- (UISceneConfiguration *)application:(UIApplication *)application
    configurationForConnectingSceneSession:(UISceneSession *)session
    options:(UISceneConnectionOptions *)options {
    UISceneConfiguration *config = [[UISceneConfiguration alloc] initWithName:nil sessionRole:session.role];
    config.delegateClass = [SynaScene class];
    return config;
}
@end

int main(int argc, char **argv) {
    @autoreleasepool {
        return UIApplicationMain(argc, argv, nil, NSStringFromClass([SynaApp class]));
    }
}
