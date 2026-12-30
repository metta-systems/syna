//! One serialized application owner per surface. Adapters supply time and presentation.
#![no_std]
extern crate alloc;

mod keys;

pub use keys::editor_key;

#[cfg(any(feature = "reload", feature = "cpu"))]
extern crate std;

#[cfg(feature = "cpu")]
pub mod cpu;

#[cfg(feature = "reload")]
mod development;

#[cfg(feature = "reload")]
pub use development::Development;
#[cfg(feature = "reload")]
pub use syna_reload as reload;
use {
    alloc::string::String,
    core::time::Duration,
    syna_core::{Rect, Size},
    syna_edit::Clipboard,
    syna_extract::Extractor,
    syna_input::PointerChange,
    syna_messaging::{Handler, Looper, Messenger},
    syna_scene::Transaction,
    syna_widgets::Ui,
};
pub use {syna_input::Modifiers, syna_scene::Presentation};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Key {
    Character(String),
    Named(NamedKey),
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NamedKey {
    Tab,
    Space,
    Enter,
    Escape,
    Backspace,
    Delete,
    ArrowUp,
    ArrowDown,
    ArrowLeft,
    ArrowRight,
    PageUp,
    PageDown,
    Home,
    End,
    ContextMenu,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

impl NamedKey {
    /// Shared key names for browser input and headless replays.
    pub fn from_name(name: &str) -> Option<Self> {
        use NamedKey::*;
        Some(match name {
            "Tab" => Tab,
            " " | "Space" => Space,
            "Enter" => Enter,
            "Escape" => Escape,
            "Backspace" => Backspace,
            "Delete" => Delete,
            "ArrowUp" => ArrowUp,
            "ArrowDown" => ArrowDown,
            "ArrowLeft" => ArrowLeft,
            "ArrowRight" => ArrowRight,
            "PageUp" => PageUp,
            "PageDown" => PageDown,
            "Home" => Home,
            "End" => End,
            "ContextMenu" => ContextMenu,
            "F1" => F1,
            "F2" => F2,
            "F3" => F3,
            "F4" => F4,
            "F5" => F5,
            "F6" => F6,
            "F7" => F7,
            "F8" => F8,
            "F9" => F9,
            "F10" => F10,
            "F11" => F11,
            "F12" => F12,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Scroll {
    Lines([f32; 2]),
    Pixels([f32; 2]),
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Viewport {
    pub size: Size,
    pub scale: f64,
}

/// One outstanding modal picker per surface. Paths are UTF-8.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileDialog {
    Open {
        extension: String,
    },
    Save {
        extension: String,
        suggested: String,
    },
}

#[derive(Debug)]
pub enum Event {
    /// Accepted by default. Call cancel_close during dispatch to defer.
    CloseRequested,
    /// Ok(None) means the user cancelled the picker.
    FileChosen(FileDialog, Result<Option<String>, String>),
    Viewport(Viewport),
    Occluded(bool),
    Focus(bool),
    Key {
        key: Key,
        text: Option<String>,
        modifiers: Modifiers,
        pressed: bool,
        repeat: bool,
    },
    Pointer {
        id: u64,
        kind: syna_input::PointerKind,
        position: [f32; 2],
        change: PointerChange,
        modifiers: Modifiers,
    },
    Scroll(Scroll),
    /// Relative scale around a position in logical surface coordinates.
    Magnify {
        position: [f32; 2],
        factor: f64,
    },
    Preedit(String, Option<(usize, usize)>),
    Commit(String),
    CancelIme,
    Access(syna_a11y::Request),
    Presented(u64),
    Closing,
}

/// Requests for a desktop window with an application-drawn title bar.
/// Closing uses the ordinary HostContext::close path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowAction {
    /// Restore the window and request focus, subject to compositor policy.
    Present,
    Drag,
    Minimize,
    ToggleMaximize,
}

#[derive(Default)]
pub struct Requests {
    pub window_action: Option<WindowAction>,
    /// Updated by the adapter from the window manager's actual state.
    pub maximized: bool,
    pub file_dialog: Option<FileDialog>,
    pub title: Option<String>,
    pub size: Option<Size>,
    /// None means unchanged. Some(None) disables input.
    pub ime: Option<Option<Rect>>,
    redraw: bool,
    deadline: Option<Duration>,
    close: bool,
}

pub struct HostContext<'a> {
    pub now: Duration,
    pub viewport: Viewport,
    pub clipboard: &'a mut dyn Clipboard,
    requests: &'a mut Requests,
}

impl HostContext<'_> {
    pub fn request_redraw(&mut self) {
        self.requests.redraw = true;
    }

    pub fn request_frame_at(&mut self, deadline: Duration) {
        self.requests.deadline = Some(
            self.requests
                .deadline
                .map_or(deadline, |old| old.min(deadline)),
        );
    }

    pub fn window_action(&mut self, action: WindowAction) {
        self.requests.window_action = Some(action);
    }

    pub fn maximized(&self) -> bool {
        self.requests.maximized
    }

    pub fn set_title(&mut self, title: impl Into<String>) {
        self.requests.title = Some(title.into());
    }

    pub fn set_ime_area(&mut self, area: Option<Rect>) {
        self.requests.ime = Some(area);
    }

    pub fn request_size(&mut self, size: Size) {
        self.requests.size = Some(size);
    }

    pub fn pick_file(&mut self, dialog: FileDialog) -> bool {
        if self.requests.file_dialog.is_some() {
            return false;
        }
        self.requests.file_dialog = Some(dialog);
        true
    }

    pub fn cancel_close(&mut self) {
        self.requests.close = false;
    }

    pub fn close(&mut self) {
        self.requests.close = true;
    }
}

#[derive(Default)]
pub struct Frame {
    pub transaction: Option<Transaction>,
    pub stats: syna_core::FrameStats,
}

/// Owned by a single looper. Native input and queued messages are never reentrant.
pub trait Application: for<'a> Handler<Self::Message, HostContext<'a>> {
    type Message: Send + 'static;

    #[cfg(feature = "reload")]
    fn development(&self) -> Option<Development<Self>>
    where
        Self: Sized,
    {
        None
    }

    /// Opt into drawing desktop decorations. The native adapter handles
    /// resize borders and the application supplies the title bar and buttons.
    fn client_decorations(&self) -> bool {
        false
    }

    fn started(&mut self, _address: Messenger<Self::Message>, _host: &mut HostContext<'_>) {}
    fn event(&mut self, event: Event, host: &mut HostContext<'_>);
    fn frame(&mut self, host: &mut HostContext<'_>) -> Frame;
    fn resources(&mut self) -> (&mut Ui, &mut Extractor);

    fn extractor(&mut self) -> &mut Extractor {
        self.resources().1
    }

    /// Optional watch set sampled only on successfully presented scenes.
    fn presentation(&self) -> Option<&Presentation> {
        None
    }

    /// Optional context for a captured frame. Called only while inspecting.
    #[cfg(feature = "inspect")]
    fn inspection(&self) -> (&'static str, syna_inspect::Subject) {
        ("update", Default::default())
    }

    fn ui(&self) -> &Ui;

    fn ui_mut(&mut self) -> &mut Ui {
        self.resources().0
    }

    fn semantics(&self, window: &mut syna_a11y::Window) {
        self.ui().accessibility(window, "Application", []);
    }
}

pub struct Window<A: Application> {
    pub app: A,
    looper: Looper<A::Message>,
    #[cfg(feature = "reload")]
    development: Option<Development<A>>,
    pub requests: Requests,
    viewport: Viewport,
    hidden: bool,
    recovery: bool,
    started: bool,
}

impl<A: Application> Window<A> {
    pub fn new(app: A, wake: impl Fn() + Send + Sync + 'static) -> Self {
        #[cfg(feature = "reload")]
        let (app, development, wake) = {
            let mut app = app;
            let shared = alloc::sync::Arc::new(wake);
            let mut development = Development::<A>::enabled()
                .then(|| app.development())
                .flatten();
            if let Some(dev) = &mut development {
                let notify = shared.clone();
                dev.start(&mut app, notify);
            }
            (app, development, move || shared())
        };
        Self {
            app,
            #[cfg(feature = "reload")]
            development,
            looper: Looper::new(256, wake),
            requests: Requests::default(),
            viewport: Viewport::default(),
            hidden: false,
            recovery: false,
            started: false,
        }
    }

    pub fn messenger(&self) -> Messenger<A::Message> {
        self.looper.messenger()
    }

    pub fn closing(&self) -> bool {
        self.requests.close
    }

    pub fn visible(&self) -> bool {
        !self.hidden && self.viewport.size.width > 0. && self.viewport.size.height > 0.
    }

    pub fn deadline(&self) -> Option<Duration> {
        self.requests.deadline
    }

    pub fn pending(&self) -> bool {
        #[cfg(feature = "reload")]
        if self.development.as_ref().is_some_and(Development::pending) {
            return true;
        }
        self.looper.pending()
    }

    pub fn due(&self, now: Duration) -> bool {
        !self.closing()
            && self.visible()
            && (self.requests.redraw || self.deadline().is_some_and(|deadline| deadline <= now))
    }

    pub fn event(&mut self, event: Event, now: Duration, clipboard: &mut dyn Clipboard) {
        #[cfg(feature = "reload")]
        if let Some(dev) = &mut self.development
            && dev.protected()
            && matches!(
                event,
                Event::Key {
                    key: Key::Named(NamedKey::F6),
                    pressed: true,
                    repeat: false,
                    ..
                }
            )
        {
            self.requests.redraw |= dev.accept(&mut self.app);
            return;
        }
        #[cfg(feature = "patch")]
        let _scope = self.development.as_ref().and_then(Development::scope);
        #[cfg(feature = "patch")]
        let first_viewport = !self.started && matches!(event, Event::Viewport(_));
        #[cfg(feature = "patch")]
        if matches!(event, Event::Presented(_))
            && let Some(dev) = &mut self.development
        {
            dev.presented();
        }
        match event {
            Event::Viewport(viewport) => {
                if self.started && viewport == self.viewport {
                    return;
                }
                self.viewport = viewport;
                self.requests.redraw = true;
            }
            Event::Occluded(hidden) => {
                self.hidden = hidden;
                self.requests.redraw |= !hidden;
            }
            Event::CloseRequested => self.requests.close = true,
            Event::Closing => {
                #[cfg(feature = "reload")]
                self.development.take();
                self.looper.close();
                self.requests.close = true;
            }
            _ => {}
        }
        let mut host = HostContext {
            now,
            viewport: self.viewport,
            clipboard,
            requests: &mut self.requests,
        };
        if !self.started && matches!(event, Event::Viewport(_)) {
            self.started = true;
            self.app.started(self.looper.messenger(), &mut host);
        }
        self.app.event(event, &mut host);
        #[cfg(feature = "patch")]
        if first_viewport && let Some(dev) = &mut self.development {
            dev.restored_viewport(&mut self.app);
        }
    }

    pub fn dispatch(&mut self, now: Duration, clipboard: &mut dyn Clipboard) {
        #[cfg(feature = "reload")]
        if let Some(dev) = &mut self.development {
            self.requests.redraw |= dev.dispatch(&mut self.app);
        }
        #[cfg(feature = "patch")]
        if let Some(dev) = &mut self.development
            && let Some(restart) = dev.patch(&mut self.app)
        {
            self.requests.redraw = true;
            if restart {
                self.requests.close = true;
                return;
            }
        }
        #[cfg(feature = "patch")]
        let _scope = self.development.as_ref().and_then(Development::scope);
        self.looper.dispatch(
            32,
            &mut self.app,
            &mut HostContext {
                now,
                viewport: self.viewport,
                clipboard,
                requests: &mut self.requests,
            },
        );
    }

    /// A rejected delta invalidates subsequent deltas until a full snapshot is accepted.
    pub fn recover(&mut self) {
        self.recovery = true;
    }

    pub fn recovering(&self) -> bool {
        self.recovery
    }

    /// Wait for outstanding credit before replacing a broken delta chain.
    pub fn take_recovery(&mut self, queue_empty: bool) -> bool {
        queue_empty && self.visible() && core::mem::take(&mut self.recovery)
    }

    pub fn frame(&mut self, now: Duration, clipboard: &mut dyn Clipboard) -> Frame {
        if !self.visible() || self.closing() {
            return Frame::default();
        }
        self.requests.redraw = false;
        if self.deadline().is_some_and(|deadline| deadline <= now) {
            self.requests.deadline = None;
        }
        let mut host = HostContext {
            now,
            viewport: self.viewport,
            clipboard,
            requests: &mut self.requests,
        };
        #[cfg(feature = "patch")]
        let _scope = self.development.as_ref().and_then(Development::scope);
        let frame = self.app.frame(&mut host);
        if let Some(deadline) = frame.stats.next_deadline {
            host.request_frame_at(deadline);
        }
        frame
    }
}

/// Substitute for a host clipboard. Each app instance owns its contents.
#[derive(Default)]
pub struct MemoryClipboard(Option<String>);

impl Clipboard for MemoryClipboard {
    fn read(&mut self) -> Option<String> {
        self.0.clone()
    }

    fn write(&mut self, text: &str) -> bool {
        self.0 = Some(text.into());
        true
    }
}

#[cfg(test)]
mod tests {
    use {super::*, syna_messaging::SendError};

    #[derive(Default)]
    struct Client {
        ui: Ui,
        extractor: Extractor,
        frames: usize,
        seen: usize,
        scale: f64,
    }

    struct Unavailable;

    impl Clipboard for Unavailable {
        fn read(&mut self) -> Option<String> {
            None
        }

        fn write(&mut self, _: &str) -> bool {
            false
        }
    }

    impl Handler<(), HostContext<'_>> for Client {
        fn handle(&mut self, _: (), host: &mut HostContext<'_>) {
            self.seen += 1;
            host.request_redraw();
        }
    }

    impl Application for Client {
        type Message = ();

        fn ui(&self) -> &Ui {
            &self.ui
        }

        fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
            (&mut self.ui, &mut self.extractor)
        }

        fn event(&mut self, event: Event, host: &mut HostContext<'_>) {
            if let Event::Focus(true) = event {
                assert!(host.clipboard.read().is_none());
                host.set_title("Focused");
                host.set_ime_area(Some(Rect::default()));
                host.request_frame_at(Duration::from_millis(12));
                host.request_frame_at(Duration::from_millis(8));
            }
        }

        fn frame(&mut self, host: &mut HostContext<'_>) -> Frame {
            self.frames += 1;
            self.scale = host.viewport.scale;
            Frame::default()
        }
    }

    fn viewport(scale: f64) -> Event {
        Event::Viewport(Viewport {
            size: Size {
                width: 480.,
                height: 240.,
            },
            scale,
        })
    }

    #[test]
    fn idle_deadline_scale_and_restore() {
        let mut window = Window::new(Client::default(), || {});
        let now = Duration::ZERO;
        window.event(viewport(1.), now, &mut Unavailable);
        assert!(window.due(now));
        window.frame(now, &mut Unavailable);
        window.event(viewport(1.), now, &mut Unavailable);
        assert!(!window.due(now));
        window.event(Event::Focus(true), now, &mut Unavailable);
        assert_eq!(window.requests.title.as_deref(), Some("Focused"));
        assert_eq!(window.requests.ime, Some(Some(Rect::default())));
        let deadline = Duration::from_millis(8);
        assert_eq!(window.deadline(), Some(deadline));
        assert!(!window.due(now));
        assert!(window.due(deadline));
        window.event(Event::Occluded(true), deadline, &mut Unavailable);
        window.event(viewport(2.), deadline, &mut Unavailable);
        window.frame(deadline, &mut Unavailable);
        assert!(!window.due(deadline));
        assert_eq!(window.app.frames, 1);
        window.event(Event::Occluded(false), deadline, &mut Unavailable);
        assert!(window.due(deadline));
        window.frame(deadline, &mut Unavailable);
        assert_eq!(window.app.scale, 2.);
        assert!(!window.due(deadline));
        window.event(
            Event::Viewport(Viewport::default()),
            deadline,
            &mut Unavailable,
        );
        assert!(!window.visible());
    }

    #[test]
    fn independent_windows_bound_work_and_wait_for_credit() {
        let mut first = Window::new(Client::default(), || {});
        let mut second = Window::new(Client::default(), || {});
        let address = first.messenger();
        for _ in 0..50 {
            address.send(()).unwrap();
        }
        second.messenger().send(()).unwrap();
        let now = Duration::ZERO;
        first.dispatch(now, &mut Unavailable);
        second.dispatch(now, &mut Unavailable);
        assert_eq!((first.app.seen, second.app.seen), (32, 1));
        assert!(first.pending());
        first.event(viewport(1.), now, &mut Unavailable);
        first.recover();
        assert!(!first.take_recovery(false));
        assert!(first.take_recovery(true));
        assert!(!first.take_recovery(true));
        first.event(Event::Closing, now, &mut Unavailable);
        assert!(matches!(address.send(()), Err(SendError::Closed(()))));
        assert!(!first.due(now));
    }
}
