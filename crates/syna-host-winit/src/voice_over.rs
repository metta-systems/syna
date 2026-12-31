//! Wake an idle event loop when NSWorkspace changes its VoiceOver status.
use {
    core::{ffi::c_void, ptr},
    objc2::{AnyThread, DefinedClass, define_class, msg_send, rc::Retained, runtime::AnyObject},
    objc2_app_kit::NSWorkspace,
    objc2_foundation::{
        NSKeyValueObservingOptions, NSObject, NSObjectNSKeyValueObserverRegistration, NSString,
        ns_string,
    },
};

type Wake = Box<dyn Fn() + Send + Sync>;

define_class!(
    // SAFETY: NSObject has no subclassing requirements. KVO may deliver on
    // another thread, so the callback only posts a thread-safe wakeup.
    #[unsafe(super(NSObject))]
    #[name = "SynaVoiceOverObserver"]
    #[ivars = Wake]
    struct Observer;

    impl Observer {
        #[unsafe(method(observeValueForKeyPath:ofObject:change:context:))]
        fn changed(&self, _key: &NSString, _object: &AnyObject, _change: &AnyObject, _context: *mut c_void) {
            (self.ivars())();
        }
    }
);

pub(super) struct Subscription(Retained<Observer>);

impl Subscription {
    pub(super) fn new(wake: impl Fn() + Send + Sync + 'static) -> Self {
        let observer = Observer::alloc().set_ivars(Box::new(wake));
        // SAFETY: Initialize the NSObject base. The subscription retains the
        // observer until it unregisters from the shared workspace in Drop.
        unsafe {
            let observer: Retained<Observer> = msg_send![super(observer), init];
            NSWorkspace::sharedWorkspace().addObserver_forKeyPath_options_context(
                &observer,
                ns_string!("voiceOverEnabled"),
                NSKeyValueObservingOptions::Initial,
                ptr::null_mut(),
            );
            Self(observer)
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        // SAFETY: Paired with the single registration in new.
        unsafe {
            NSWorkspace::sharedWorkspace()
                .removeObserver_forKeyPath(&self.0, ns_string!("voiceOverEnabled"));
        }
    }
}

#[test]
fn workspace_delivers_initial_status_on_each_subscription() {
    for _ in 0..2 {
        let (sender, receiver) = std::sync::mpsc::channel();
        let subscription = Subscription::new(move || {
            let _ = sender.send(());
        });
        receiver.try_recv().expect("initial KVO notification");
        drop(subscription);
        assert!(matches!(
            receiver.try_recv(),
            Err(std::sync::mpsc::TryRecvError::Disconnected)
        ));
    }
}
