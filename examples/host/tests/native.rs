//! Send AppKit events only to this test's own windows. No global input permissions.
#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    test::run()
}

#[cfg(target_os = "macos")]
mod test {
    use {
        core::time::Duration,
        host_demo::{Counter, Message},
        objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSWindow},
        objc2_foundation::{MainThreadMarker, NSPoint, NSSize, NSString},
        std::sync::mpsc,
        syna::{
            Ui,
            extract::Extractor,
            host::{Application, Event, Frame, HostContext},
            messaging::{Handler, Messenger},
        },
    };

    struct Probe {
        counter: Counter,
        presented: mpsc::Sender<u64>,
        reject_next: bool,
        rejected: bool,
    }

    impl Handler<Message, HostContext<'_>> for Probe {
        fn handle(&mut self, message: Message, host: &mut HostContext<'_>) {
            self.counter.handle(message, host);
            self.reject_next = !self.rejected;
        }
    }

    impl Application for Probe {
        type Message = Message;

        fn started(&mut self, address: Messenger<Message>, host: &mut HostContext<'_>) {
            self.counter.started(address, host);
        }

        fn ui(&self) -> &Ui {
            self.counter.ui()
        }

        fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
            self.counter.resources()
        }

        fn event(&mut self, event: Event, host: &mut HostContext<'_>) {
            if let Event::Presented(epoch) = event {
                let _ = self.presented.send(epoch);
            }
            self.counter.event(event, host);
        }

        fn frame(&mut self, host: &mut HostContext<'_>) -> Frame {
            let mut frame = self.counter.frame(host);
            if self.reject_next
                && let Some(delta) = &mut frame.transaction
            {
                delta.base = Some(u64::MAX);
                self.rejected = true;
                self.reject_next = false;
                println!("Injected stale base at epoch {}", delta.epoch);
            }
            frame
        }
    }

    fn with_window(title: &str, action: impl FnOnce(&NSWindow) + Send) -> bool {
        let mut found = false;
        dispatch2::DispatchQueue::main().exec_sync(|| {
            let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
            for window in app.windows().iter() {
                if window.isVisible() && window.title().to_string() == title {
                    action(&window);
                    found = true;
                    break;
                }
            }
        });
        found
    }

    fn wait_window(title: &str, visible: bool) {
        for _ in 0..100 {
            if with_window(title, |_| {}) == visible {
                return;
            }
            std::thread::sleep(Duration::from_millis(40));
        }
        panic!("Expected {title} visibility {visible}");
    }

    fn press(title: &str, code: u16, value: &str) {
        assert!(with_window(title, |window| {
            window.makeKeyWindow();
            let text = NSString::from_str(value);
            for kind in [NSEventType::KeyDown, NSEventType::KeyUp] {
                let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                    kind,
                    NSPoint::default(),
                    NSEventModifierFlags::empty(),
                    0.,
                    window.windowNumber(),
                    None,
                    &text,
                    &text,
                    false,
                    code
                ).unwrap();
                window.sendEvent(&event);
            }
        }));
    }

    pub fn run() {
        let (presented, frames) = mpsc::channel();
        let app = Probe {
            counter: Counter::new(false),
            presented,
            reject_next: false,
            rejected: false,
        };
        // Fail instead of leaving a native loop alive if a callback never returns.
        std::thread::spawn(|| {
            std::thread::sleep(Duration::from_secs(20));
            eprintln!("Native test timeout");
            std::process::exit(1);
        });
        let driver = std::thread::spawn(move || {
            let next = || frames.recv_timeout(Duration::from_secs(8)).unwrap();
            let mut epoch = next();
            println!("Initial presentation {epoch}");
            assert!(with_window("Syna", |window| {
                assert_eq!(window.contentMinSize(), NSSize::new(320., 200.));
                window.setContentSize(NSSize::new(480., 320.));
            }));
            let before_resize = epoch;
            while epoch == before_resize {
                epoch = next();
            }
            println!("Resized presentation {epoch}");
            for (index, title) in ["Syna", "Count: 1"].into_iter().enumerate() {
                press(title, 111, "\u{f70f}");
                wait_window("Syna Inspector", true);
                std::thread::sleep(Duration::from_millis(300));
                if index == 0 {
                    press("Syna Inspector", 53, "\u{1b}");
                } else {
                    assert!(with_window("Syna Inspector", |window| window.performClose(None)));
                }
                wait_window("Syna Inspector", false);
                while let Ok(latest) = frames.try_recv() {
                    epoch = latest;
                }
                press(title, 49, " ");
                wait_window(&format!("Count: {}", index + 1), true);
                loop {
                    let latest = next();
                    if latest > epoch {
                        epoch = latest;
                        break;
                    }
                }
                println!("Inspector closed, input presented at epoch {epoch}");
            }
            press("Count: 2", 53, "\u{1b}");
        });
        syna_host_winit::run(
            app,
            syna_host_winit::Options {
                inspector_fonts: Some(host_demo::fonts),
                ..Default::default()
            },
        )
        .unwrap();
        driver.join().unwrap();
    }
}
