extern crate alloc;
#[path = "../../common/keys.rs"]
mod keys;
mod reader;
mod replay;

use alloc::sync::Arc;
use core::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use reader::Reader;
use std::time::Instant;
use syna::accesskit::{Adapter, Event as AccessEvent, Response};
use syna::edit::{Edit, Movement};
use syna::{
    Size,
    render::{Event, OfferError, Worker},
    wgpu::Gpu,
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::{Ime, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{Window, WindowId},
};

#[derive(Debug)]
enum Wake {
    Credit,
    #[cfg(feature = "live-inspector")]
    Damage(syna::inspect::Damage),
    #[cfg(feature = "live-inspector")]
    CloseInspector(WindowId),
    Geometry,
    Show,
    Presented,
    Retry,
    Access(AccessEvent),
    Timeout,
    Finish,
    AfterClose,
    Stopped,
}
impl From<syna::accesskit::Event> for Wake {
    fn from(event: syna::accesskit::Event) -> Self {
        Self::Access(event)
    }
}

struct App {
    #[cfg(feature = "live-inspector")]
    inspector: Option<syna_live_inspector::Inspector>,
    #[cfg(feature = "live-inspector")]
    inspecting: Arc<core::sync::atomic::AtomicBool>,
    reader: Reader,
    window: Option<Arc<Window>>,
    worker: Option<Worker>,
    adapter: Option<Adapter>,
    proxy: EventLoopProxy<Wake>,
    physical: Arc<AtomicU64>,
    recover: bool,
    cursor: [f32; 2],
    start: Instant,
    smoke: bool,
    reduced: bool,
    presented: bool,
    hidden: bool,
    retry: Option<Instant>,
    resized: bool,
    dragging: bool,
    modifiers: ModifiersState,
    ime: bool,
}

impl App {
    #[cfg(feature = "live-inspector")]
    fn toggle_inspector(&mut self, events: &ActiveEventLoop) {
        if let Some(inspector) = &self.inspector {
            // Leave the native key/close callback before destroying its window.
            let _ = self.proxy.send_event(Wake::CloseInspector(inspector.id()));
        } else {
            self.open_inspector(events);
        }
    }
    #[cfg(feature = "live-inspector")]
    fn close_inspector(&mut self, id: WindowId) {
        if self
            .inspector
            .as_ref()
            .is_some_and(|inspector| inspector.id() == id)
        {
            self.inspecting.store(false, Ordering::Relaxed);
            self.reader.history = None;
            self.reader.ui.layout.stop_trace();
            if !self.adapter.as_ref().is_some_and(Adapter::active) {
                self.reader.bridge.clear();
            }
            let window = self.window.as_ref().unwrap();
            if !self.smoke && !window.has_focus() {
                window.focus_window();
            }
            self.inspector = None;
            window.request_redraw();
        }
    }
    #[cfg(feature = "live-inspector")]
    fn open_inspector(&mut self, events: &ActiveEventLoop) {
        let inspector = syna_live_inspector::Inspector::open(events, reader::fonts()).unwrap();
        inspector.refresh();
        self.inspector = Some(inspector);
        let mut history = syna::inspect::History::new(120);
        if self.reader.extractor.scene().epoch != 0 {
            history.attach(Reader::inspection_subject(
                &self.reader.view,
                &self.reader.ui.world,
            ));
        }
        self.reader.history = Some(history);
        self.inspecting.store(true, Ordering::Relaxed);
    }
    fn draw(&mut self, redraw: bool) {
        let Some(worker) = self.worker.as_mut() else {
            return;
        };
        if self.hidden {
            return;
        }
        let window = self.window.as_ref().unwrap();
        let size = window.inner_size();
        if size.width == 0 || size.height == 0 {
            return;
        }
        self.physical.store(
            (u64::from(size.width) << 32) | u64::from(size.height),
            Ordering::Relaxed,
        );
        let scale = window.scale_factor();
        let logical = size.to_logical::<f32>(scale);
        self.reader.resize(Size {
            width: logical.width,
            height: logical.height,
        });
        let delta = self.reader.frame_at(worker.elapsed(), self.reduced).0;
        #[cfg(feature = "live-inspector")]
        if let Some(inspector) = &self.inspector {
            inspector.refresh();
        }
        if delta.is_some() {
            self.reader.watch_controls();
        }
        if self.ime != self.reader.view.editing() {
            self.ime = self.reader.view.editing();
            window.set_ime_allowed(self.ime);
            window.set_title(if self.ime {
                "Syna  /  Editing in memory  ·  Esc to view"
            } else {
                "Syna  /  Reading room  ·  F2 to edit"
            });
        }
        if let Some(rect) = self.reader.view.caret() {
            window.set_ime_cursor_area(
                LogicalPosition::new(rect.x, rect.y),
                LogicalSize::new(rect.size.width, rect.size.height),
            );
        }
        if let Some(destination) = self.reader.external.take() {
            window.set_title(&format!("Syna  /  {destination}"));
        }
        self.adapter
            .as_mut()
            .unwrap()
            .update_if_active(|| self.reader.accessibility(scale));
        if self.recover && worker.queued() != 0 {
            return;
        }
        let journal = if self.recover {
            Some(self.reader.extractor.scene().snapshot())
        } else {
            delta
        };
        if let Some(journal) = journal {
            match worker.offer(journal) {
                Ok(()) => self.recover = false,
                Err(OfferError::Busy(_)) => self.recover = true,
                Err(error) => panic!("render submission failed {error}"),
            }
        } else if redraw {
            worker.request_redraw()
        }
    }
    fn shutdown(&mut self) {
        if let Some(worker) = self.worker.take() {
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                drop(worker);
                let _ = proxy.send_event(Wake::Stopped);
            });
        }
    }
}

impl ApplicationHandler<Wake> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_title("Syna  /  Reading room")
                        .with_visible(false)
                        .with_inner_size(LogicalSize::new(1000, 760))
                        .with_min_inner_size(LogicalSize::new(340, 300)),
                )
                .unwrap(),
        );
        self.adapter = Some(Adapter::attach(events, &window, self.proxy.clone()));
        let mut extent: (u32, u32) = window.inner_size().into();
        let mut gpu = Gpu::window(window.clone(), extent.0, extent.1).unwrap();
        let physical = self.physical.clone();
        let credit = self.proxy.clone();
        let display = self.proxy.clone();
        let mut first = true;
        let mut awaiting_presentation = true;
        let smoke = self.smoke;
        let feedback = self.reader.presentation.clone();
        #[cfg(feature = "live-inspector")]
        let inspecting = self.inspecting.clone();
        self.worker = Some(Worker::spawn_with_retirement(
            2,
            2 * 1024 * 1024,
            move || {
                let _ = credit.send_event(Wake::Credit);
            },
            move |scene, damage, _ops| {
                let size = physical.load(Ordering::Relaxed);
                let next = ((size >> 32) as u32, size as u32);
                if next != extent {
                    gpu.resize(next.0, next.1);
                    gpu.size_surface(next.0, next.1);
                    extent = next;
                }
                let scale = extent.0 as f32 / scene.items()[0].bounds.size.width;
                let retired = gpu.draw_scaled(scene, Some(damage), scale)?;
                #[cfg(feature = "live-inspector")]
                if inspecting.load(Ordering::Relaxed) {
                    let _ = display.send_event(Wake::Damage(syna::inspect::Damage::new(
                        scene.epoch,
                        _ops.is_empty(),
                        damage,
                    )));
                }
                if gpu.last_draw_presented() && feedback.publish(scene) {
                    let _ = display.send_event(Wake::Geometry);
                }
                if first {
                    first = false;
                    let _ = display.send_event(Wake::Show);
                } else if !gpu.last_draw_presented() {
                    let _ = display.send_event(Wake::Retry);
                } else if awaiting_presentation {
                    awaiting_presentation = false;
                    let _ = display.send_event(Wake::Presented);
                } else if smoke && scene.items()[0].bounds.size.width == 520. {
                    let _ = display.send_event(Wake::Finish);
                } else if smoke && scene.items()[0].bounds.size.width == 540. {
                    let _ = display.send_event(Wake::AfterClose);
                }
                Ok(retired)
            },
        ));
        self.window = Some(window);
        #[cfg(feature = "live-inspector")]
        if std::env::args().any(|arg| arg == "--inspect") {
            self.toggle_inspector(events);
        }
        self.draw(true);
        if self.smoke {
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_secs(10));
                let _ = proxy.send_event(Wake::Timeout);
            });
        }
    }

    fn user_event(&mut self, events: &ActiveEventLoop, wake: Wake) {
        if matches!(wake, Wake::Stopped) {
            events.exit();
            return;
        }
        let Some(worker) = self.worker.as_mut() else {
            return;
        };
        let window = self.window.as_ref().unwrap();
        match wake {
            Wake::Geometry => {
                self.reader.presentation.acknowledge();
                #[cfg(feature = "live-inspector")]
                if let Some(inspector) = &self.inspector {
                    inspector.refresh();
                }
                if self.adapter.as_ref().unwrap().active() {
                    self.adapter
                        .as_mut()
                        .unwrap()
                        .update_if_active(|| self.reader.control_update());
                }
            }
            #[cfg(feature = "live-inspector")]
            Wake::CloseInspector(id) => {
                self.close_inspector(id);
                if self.smoke && self.resized {
                    let _ = self
                        .window
                        .as_ref()
                        .unwrap()
                        .request_inner_size(LogicalSize::new(540, 600));
                }
            }
            #[cfg(feature = "live-inspector")]
            Wake::Damage(damage) => {
                if let (Some(history), Some(inspector)) =
                    (&mut self.reader.history, &self.inspector)
                {
                    history.rendered(damage);
                    if !damage.redraw {
                        inspector.refresh();
                    }
                }
            }
            Wake::Credit => {
                while let Some(event) = worker.poll() {
                    match event {
                        Event::Retired { through } => self.reader.extractor.retire_through(through),
                        Event::Applied { result: Err(_), .. } => self.recover = true,
                        Event::Failed(error) => panic!("renderer failed {error}"),
                        _ => {}
                    }
                }
                if self.recover && worker.queued() == 0 {
                    self.draw(false)
                }
            }
            Wake::Presented => {
                self.presented = true;
                self.retry = None;
                if self.smoke {
                    println!("Presented before input at {:?}", self.start.elapsed());
                    let _ = window.request_inner_size(LogicalSize::new(520, 600));
                    self.reader.switch_colors();
                    self.reader.switch_type();
                    self.reader.toggle();
                    self.reader
                        .edit(syna::Command::Custom(Edit::Insert("Sample ".into())));
                    self.reader
                        .view
                        .preedit(&mut self.reader.ui, "日本".into(), Some((3, 3)));
                    self.draw(false);
                    self.reader.view.commit_ime(&mut self.reader.ui, "日本");
                    assert!(
                        self.reader
                            .view
                            .source()
                            .to_string()
                            .starts_with("Sample 日本")
                    );
                    self.draw(false);
                }
            }
            Wake::Show => {
                window.set_visible(true);
                self.hidden = false;
                if self.smoke {
                    println!(
                        "Window visible {:?}, minimized {:?}",
                        window.is_visible(),
                        window.is_minimized()
                    );
                }
                window.request_redraw();
                self.draw(true);
            }
            // Metal may report occlusion before winit sends the matching event.
            // Avoid an unbounded request_redraw / worker wake loop.
            Wake::Retry if !self.hidden => {
                self.retry
                    .get_or_insert_with(|| Instant::now() + Duration::from_millis(100));
            }
            Wake::Access(event) => {
                match self.adapter.as_mut().unwrap().event(
                    event,
                    &mut self.reader.bridge,
                    &self.reader.ui.world,
                ) {
                    Response::Ignore => return,
                    Response::Refresh => {}
                    Response::Request(request) => self.reader.dispatch_access(request),
                }
                self.draw(false);
            }
            Wake::Timeout => {
                self.resized = false;
                self.shutdown()
            }
            Wake::Finish if !self.resized => {
                self.resized = true;
                #[cfg(feature = "live-inspector")]
                if let Some(inspector) = &self.inspector {
                    assert!(inspector.presented(), "missing inspector frame");
                    assert!(
                        self.reader
                            .history
                            .as_ref()
                            .unwrap()
                            .frames()
                            .iter()
                            .any(|record| record.damage.is_some())
                    );
                    println!("Inspector presented and received renderer damage");
                    let id = inspector.id();
                    self.window_event(events, id, WindowEvent::CloseRequested);
                    return;
                }
                self.shutdown()
            }
            Wake::AfterClose if self.resized => {
                println!("Markdown presented after inspector closed");
                self.shutdown()
            }
            _ => {}
        }
    }

    fn window_event(&mut self, _events: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        #[cfg(feature = "live-inspector")]
        if let Some(inspector) = &mut self.inspector
            && id == inspector.id()
        {
            if matches!(event, WindowEvent::RedrawRequested) {
                let window = self.window.as_ref().unwrap();
                inspector.update_accessibility(window.has_focus(), || {
                    if !self.adapter.as_ref().unwrap().active() {
                        self.reader.accessibility(window.scale_factor());
                    }
                    self.reader.bridge.snapshot()
                });
            }
            if !inspector
                .event(
                    event,
                    &self.reader.ui.world,
                    &self.reader.ui.layout,
                    self.reader.history.as_ref().unwrap(),
                )
                .unwrap()
            {
                self.toggle_inspector(_events);
            }
            return;
        }
        if self.window.as_ref().is_none_or(|window| window.id() != id) {
            return;
        }
        if self.worker.is_none() {
            return;
        }
        let window = self.window.as_ref().unwrap();
        self.adapter.as_mut().unwrap().process_event(window, &event);
        let scale = window.scale_factor();
        match event {
            WindowEvent::CloseRequested => return self.shutdown(),
            WindowEvent::Occluded(hidden) => {
                self.hidden = hidden;
                self.worker.as_mut().unwrap().set_occluded(hidden);
                return self.draw(true);
            }
            WindowEvent::RedrawRequested | WindowEvent::ScaleFactorChanged { .. } => {
                return self.draw(true);
            }
            WindowEvent::Resized(_) => return self.draw(true),
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = modifiers.state();
                return;
            }
            WindowEvent::Focused(true) => {}
            WindowEvent::Focused(false) => {
                self.dragging = false;
                self.modifiers = ModifiersState::default();
                if self.reader.view.composing() {
                    self.reader
                        .view
                        .preedit(&mut self.reader.ui, String::new(), None);
                }
            }
            WindowEvent::Ime(event) => match event {
                Ime::Preedit(text, cursor) => {
                    self.reader.view.preedit(&mut self.reader.ui, text, cursor)
                }
                Ime::Commit(text) => self.reader.view.commit_ime(&mut self.reader.ui, &text),
                Ime::Disabled => self
                    .reader
                    .view
                    .preedit(&mut self.reader.ui, String::new(), None),
                _ => return,
            },
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                if !event.repeat {
                    match &event.logical_key {
                        #[cfg(feature = "live-inspector")]
                        Key::Named(NamedKey::F12) => {
                            self.toggle_inspector(_events);
                            return;
                        }
                        Key::Named(NamedKey::F3) => {
                            self.reader.switch_colors();
                            return self.draw(false);
                        }
                        Key::Named(NamedKey::F5) => {
                            self.reader.switch_language();
                            return self.draw(false);
                        }
                        Key::Named(NamedKey::F4) => {
                            self.reader.switch_type();
                            return self.draw(false);
                        }
                        _ => {}
                    }
                }
                if self.reader.view.composing() {
                    return;
                }
                let editing = self.reader.view.editing();
                let key = &event.logical_key;
                if !event.repeat
                    && (*key == Key::Named(NamedKey::F2)
                        || (editing && *key == Key::Named(NamedKey::Escape)))
                {
                    self.reader.toggle();
                    return self.draw(false);
                }
                if !editing && *key == Key::Named(NamedKey::Tab) {
                    self.reader.focus_link(self.modifiers.shift_key());
                    return self.draw(false);
                }
                if !editing && *key == Key::Named(NamedKey::Enter) {
                    self.reader.activate();
                    return self.draw(false);
                }
                if (editing
                    || self.modifiers.shift_key()
                    || self.modifiers.control_key()
                    || self.modifiers.super_key())
                    && let Some(operation) =
                        keys::editor_key(key, event.text.as_deref(), self.modifiers, Edit::Newline)
                {
                    self.reader.edit(operation);
                    return self.draw(false);
                }
                if let Key::Named(key) = event.logical_key {
                    if !editing && self.adapter.as_ref().unwrap().active() {
                        let direction = match key {
                            NamedKey::ArrowLeft => Some(Movement::Left),
                            NamedKey::ArrowRight => Some(Movement::Right),
                            NamedKey::ArrowUp => Some(Movement::Up),
                            NamedKey::ArrowDown => Some(Movement::Down),
                            _ => None,
                        };
                        if let Some(direction) = direction {
                            if self.reader.step_table(direction) {
                                return self.draw(false);
                            }
                            if matches!(direction, Movement::Up | Movement::Down) {
                                self.reader.step_reading_focus(key == NamedKey::ArrowDown);
                                return self.draw(false);
                            }
                        }
                    }
                    match key {
                        NamedKey::ArrowUp => self.reader.scroll(-44.),
                        NamedKey::ArrowDown => self.reader.scroll(44.),
                        NamedKey::PageUp => self.reader.page(-1.),
                        NamedKey::Space | NamedKey::PageDown => self.reader.page(1.),
                        NamedKey::Home => self.reader.scroll(-f32::MAX),
                        NamedKey::End => self.reader.scroll(f32::MAX),
                        NamedKey::ArrowLeft => self.reader.section(false),
                        NamedKey::ArrowRight => self.reader.section(true),
                        _ => return,
                    }
                    if !editing {
                        self.reader.focus_visible_text();
                    }
                }
            }
            WindowEvent::MouseWheel { delta, .. } => self.reader.scroll(match delta {
                MouseScrollDelta::LineDelta(_, lines) => -lines * 44.,
                MouseScrollDelta::PixelDelta(point) => -point.to_logical::<f32>(scale).y,
            }),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position.to_logical::<f32>(scale).into();
                if !self.dragging {
                    return;
                }
                self.reader.drag(self.cursor, true);
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                if state.is_pressed() {
                    self.dragging = self.reader.click(self.cursor);
                } else if self.dragging {
                    self.dragging = false;
                    self.reader.activate();
                }
            }
            _ => return,
        }
        self.draw(false)
    }
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self
            .retry
            .is_some_and(|deadline| deadline <= Instant::now())
        {
            self.retry = None;
            self.draw(true);
        }
        events.set_control_flow(self.retry.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
const SAMPLE: &str = include_str!("../sample.md");
fn main() {
    let reduced = std::env::args().any(|arg| arg == "--reduced-motion");
    let argument = std::env::args().skip(1).find(|arg| {
        arg != "--reduced-motion"
            && !(cfg!(feature = "inspect") && arg == "--record")
            && !(cfg!(feature = "live-inspector") && arg == "--inspect")
    });
    let source = match argument.as_deref() {
        #[cfg(feature = "inspect")]
        Some("--inspect-trace") => return replay::inspect(),
        #[cfg(not(feature = "live-inspector"))]
        Some("--inspect") => {
            eprintln!("Enable the live-inspector feature to open the inspector window.");
            return;
        }
        #[cfg(not(feature = "inspect"))]
        Some("--inspect-trace" | "--record") => {
            eprintln!("Enable the inspect feature to record a trace.");
            return;
        }
        Some("--gpu-stall") => return replay::gpu_stall(),
        Some("--locales") => return replay::locales(),
        Some("--typing") => return replay::typing(),
        Some("--gpu-replay") => return replay::run(true),
        Some("--replay") => return replay::run(false),
        Some("--smoke") | None => SAMPLE.to_owned(),
        Some(path) => {
            std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path} {error}"))
        }
    };
    let events = EventLoop::<Wake>::with_user_event().build().unwrap();
    let mut app = App {
        #[cfg(feature = "live-inspector")]
        inspector: None,
        #[cfg(feature = "live-inspector")]
        inspecting: Arc::default(),
        reader: Reader::new(source),
        window: None,
        adapter: None,
        worker: None,
        proxy: events.create_proxy(),
        physical: Arc::default(),
        recover: false,
        cursor: [0.; 2],
        start: Instant::now(),
        presented: false,
        reduced,
        smoke: argument.as_deref() == Some("--smoke"),
        hidden: false,
        retry: None,
        resized: false,
        dragging: false,
        modifiers: ModifiersState::default(),
        ime: false,
    };
    events.run_app(&mut app).unwrap();
    if app.smoke {
        assert!(app.presented, "missing startup frame");
        assert!(app.resized, "missing resize");
        #[cfg(feature = "live-inspector")]
        assert!(app.inspector.is_none() && app.reader.history.is_none());
    }
}
