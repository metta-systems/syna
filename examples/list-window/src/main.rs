extern crate alloc;
mod accessibility;
mod chat;
#[path = "../../common/keys.rs"]
mod keys;
mod landscape;
mod replay;

use alloc::sync::Arc;
use chat::Chat;
use core::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use std::time::Instant;
use syna::accesskit::{Adapter, Event as AccessEvent, Response};
use syna::host::{Key, Modifiers, NamedKey};
use syna::{
    Command, ListAction, PointerButton, PointerChange, Size,
    edit::Edit,
    render::{Event, OfferError, Worker},
    wgpu::Gpu,
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::{Ime, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Window, WindowId},
};

#[derive(Debug)]
enum Wake {
    Credit,
    Show,
    Presented,
    Retry,
    Access(AccessEvent),
    Timeout,
    Finish,
    Stopped,
}
impl From<syna::accesskit::Event> for Wake {
    fn from(event: syna::accesskit::Event) -> Self {
        Self::Access(event)
    }
}

fn keyboard(key: &Key, repeat: bool) -> Option<ListAction> {
    use NamedKey::*;
    let Key::Named(key) = key else { return None };
    Some(match key {
        ArrowUp => ListAction::Previous,
        ArrowDown => ListAction::Next,
        PageUp => ListAction::PageUp,
        PageDown => ListAction::PageDown,
        Home => ListAction::First,
        End => ListAction::Last,
        Tab => ListAction::Focus(true),
        Enter | Space if !repeat => ListAction::ActivateSelection,
        _ => return None,
    })
}

fn key_pressed(chat: &mut Chat, key: &Key, repeat: bool, modifiers: Modifiers) {
    use NamedKey::*;
    if *key == Key::Named(F5) {
        if !repeat {
            chat.switch_language();
        }
        return;
    }
    if chat.session.is_some() && chat.menu.is_none() {
        edit_key(chat, key, None, modifiers);
        return;
    }
    if !repeat {
        match key {
            Key::Named(F2) if chat.menu.is_none() => {
                chat.run_command(Command::Custom(chat::menu::MessageCommand::Edit));
                return;
            }
            Key::Character(letter)
                if (modifiers.meta || modifiers.control) && letter.eq_ignore_ascii_case("s") =>
            {
                let command = if modifiers.shift {
                    Command::Custom(chat::menu::MessageCommand::RemoveSaved)
                } else {
                    Command::Save
                };
                chat.run_command(command);
                return;
            }
            Key::Named(Delete) => {
                chat.run_command(Command::Delete);
                return;
            }
            Key::Named(ContextMenu) | Key::Named(F10)
                if *key == Key::Named(ContextMenu) || modifiers.shift =>
            {
                if chat.menu.is_none()
                    && let Some(key) = chat.list.selected()
                {
                    chat.context_for(key)
                }
                return;
            }
            _ => {}
        }
    }
    if chat.menu.is_some() {
        match key {
            Key::Named(Escape) => chat.dismiss(),
            Key::Named(ArrowUp) => chat.menu_step(true),
            Key::Named(ArrowDown) => chat.menu_step(false),
            Key::Named(Tab) => chat.menu_step(modifiers.shift),
            Key::Named(Enter | Space) if !repeat => chat.menu_activate(),
            _ => {}
        }
    } else if let Some(action) = keyboard(key, repeat) {
        chat.action(action)
    }
}

fn edit_key(chat: &mut Chat, key: &Key, text: Option<&str>, modifiers: Modifiers) {
    let enter = if modifiers.shift {
        Edit::Newline
    } else {
        Edit::Commit
    };
    if let Some(command) = keys::editor_key(key, text, modifiers, enter) {
        chat.edit(command);
    }
}

fn ime(chat: &mut Chat, event: Ime) {
    match event {
        Ime::Enabled => {}
        Ime::Preedit(text, cursor) => chat.compose(&text, cursor, false),
        Ime::Commit(text) => chat.compose(&text, None, true),
        Ime::Disabled => chat.compose("", None, false),
    }
}

struct App {
    chat: Chat,
    window: Option<Arc<Window>>,
    worker: Option<Worker>,
    adapter: Option<Adapter>,
    proxy: EventLoopProxy<Wake>,
    physical: Arc<AtomicU64>,
    recover: bool,
    cursor: [f32; 2],
    modifiers: Modifiers,
    start: Instant,
    smoke: bool,
    presented: bool,
    hidden: bool,
    retry: Option<Instant>,
    ime_allowed: bool,
    ime_area: Option<syna::Rect>,
}

impl App {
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
        self.chat.resize(Size {
            width: logical.width,
            height: logical.height,
        });
        let delta = self.chat.frame(self.start.elapsed());
        let allowed = self.chat.session.is_some() && self.chat.menu.is_none();
        if allowed != self.ime_allowed {
            window.set_ime_allowed(allowed);
            self.ime_allowed = allowed;
        }
        let area = self.chat.caret_bounds().filter(|_| allowed);
        if area != self.ime_area {
            self.ime_area = area;
            if let Some(rect) = area {
                window.set_ime_cursor_area(
                    LogicalPosition::new(rect.x, rect.y),
                    LogicalSize::new(rect.size.width, rect.size.height),
                );
            }
        }
        self.adapter
            .as_mut()
            .unwrap()
            .update_if_active(|| self.chat.accessibility(scale));
        if self.recover && worker.queued() != 0 {
            return;
        }
        let journal = if self.recover {
            Some(self.chat.extractor.scene().snapshot())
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
                        .with_title(self.chat.window_title())
                        .with_visible(false)
                        .with_inner_size(LogicalSize::new(640, 760))
                        .with_min_inner_size(LogicalSize::new(340, 300)),
                )
                .unwrap(),
        );
        self.adapter = Some(Adapter::attach(
            events,
            &window,
            self.proxy.clone(),
            &mut self.chat.ui.system_accessibility,
        ));
        let mut extent: (u32, u32) = window.inner_size().into();
        let mut gpu = Gpu::window(window.clone(), extent.0, extent.1).unwrap();
        let physical = self.physical.clone();
        let credit = self.proxy.clone();
        let display = self.proxy.clone();
        let mut first = true;
        let mut awaiting_presentation = true;
        self.worker = Some(Worker::spawn_with_retirement(
            2,
            2 * 1024 * 1024,
            move || {
                let _ = credit.send_event(Wake::Credit);
            },
            move |scene, damage, _| {
                let size = physical.load(Ordering::Relaxed);
                let next = ((size >> 32) as u32, size as u32);
                if next != extent {
                    gpu.resize(next.0, next.1);
                    gpu.size_surface(next.0, next.1);
                    extent = next;
                }
                let scale = extent.0 as f32 / scene.items()[0].bounds.size.width;
                let retired = gpu.draw_scaled(scene, Some(damage), scale)?;
                if first {
                    first = false;
                    let _ = display.send_event(Wake::Show);
                } else if !gpu.last_draw_presented() {
                    let _ = display.send_event(Wake::Retry);
                } else if awaiting_presentation {
                    awaiting_presentation = false;
                    let _ = display.send_event(Wake::Presented);
                }
                Ok(retired)
            },
        ));
        self.window = Some(window);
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
            Wake::Credit => {
                while let Some(event) = worker.poll() {
                    match event {
                        Event::Retired { through } => self.chat.extractor.retire_through(through),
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
                    self.chat.action(ListAction::Last);
                    self.chat.context_for(99_999);
                    self.draw(false);
                    self.chat
                        .run_command(Command::Custom(chat::menu::MessageCommand::Edit));
                    self.chat.edit(Command::SelectAll);
                    self.chat
                        .edit(Command::Custom(Edit::Insert("Hello שלום مرحبا".into())));
                    self.draw(false);
                    let proxy = self.proxy.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(1));
                        let _ = proxy.send_event(Wake::Finish);
                    });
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
                    &mut self.chat.bridge,
                    &self.chat.ui.world,
                ) {
                    Response::Ignore => return,
                    Response::Refresh => {}
                    Response::Request(request) => self.chat.dispatch_access(request),
                }
                self.draw(false);
            }
            Wake::Timeout | Wake::Finish => self.shutdown(),
            _ => {}
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if self.worker.is_none() {
            return;
        }
        let window = self.window.as_ref().unwrap();
        self.adapter.as_mut().unwrap().process_event(
            window,
            &event,
            &mut self.chat.ui.system_accessibility,
        );
        let scale = window.scale_factor();
        match event {
            WindowEvent::CloseRequested => return self.shutdown(),
            WindowEvent::Occluded(hidden) => {
                self.hidden = hidden;
                return self.draw(true);
            }
            WindowEvent::RedrawRequested
            | WindowEvent::Resized(_)
            | WindowEvent::ScaleFactorChanged { .. } => return self.draw(true),
            WindowEvent::Focused(focused) => self.chat.window_focus(focused, self.start.elapsed()),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                let key = syna_host_winit::keyboard::logical_key(&event.logical_key);
                let switch_language = key == Key::Named(NamedKey::F5);
                if self.chat.session.is_some() && self.chat.menu.is_none() && !switch_language {
                    edit_key(&mut self.chat, &key, event.text.as_deref(), self.modifiers);
                } else {
                    key_pressed(&mut self.chat, &key, event.repeat, self.modifiers);
                    if switch_language && !event.repeat {
                        window.set_title(&self.chat.window_title());
                    }
                }
            }
            WindowEvent::Ime(event) if self.ime_allowed => {
                ime(&mut self.chat, event);
            }
            WindowEvent::ModifiersChanged(modifiers) => {
                self.modifiers = syna_host_winit::keyboard::modifiers(modifiers.state());
                return;
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position.to_logical::<f32>(scale).into();
                if self.chat.menu.is_some() {
                    self.chat
                        .menu_pointer(self.cursor, PointerChange::Move, self.start.elapsed());
                } else if self
                    .chat
                    .session
                    .as_ref()
                    .is_some_and(|session| session.dragging)
                {
                    self.chat.edit_pointer(self.cursor, None, false);
                } else {
                    return;
                }
            }
            WindowEvent::MouseInput {
                button: MouseButton::Right,
                state,
                ..
            } if state.is_pressed() => self.chat.context_at(self.cursor),
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } if self.chat.menu.is_some() => {
                let change = if state.is_pressed() {
                    PointerChange::Down(PointerButton::Primary)
                } else {
                    PointerChange::Up(PointerButton::Primary)
                };
                self.chat
                    .menu_pointer(self.cursor, change, self.start.elapsed());
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                if self.chat.session.is_some() {
                    self.chat.edit_pointer(
                        self.cursor,
                        Some(state.is_pressed()),
                        self.modifiers.shift,
                    );
                } else {
                    self.chat
                        .pointer(self.cursor[0], self.cursor[1], state.is_pressed())
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let amount = match delta {
                    MouseScrollDelta::LineDelta(_, lines) => f64::from(lines) * 44.,
                    MouseScrollDelta::PixelDelta(position) => position.y / scale,
                };
                self.chat.action(ListAction::Scroll(-amount));
            }
            _ => return,
        }
        self.draw(false);
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.worker.is_none()
            || self.hidden
            || self.window.as_ref().is_none_or(|window| {
                let size = window.inner_size();
                size.width == 0 || size.height == 0
            })
        {
            events.set_control_flow(ControlFlow::Wait);
            return;
        }
        let retry = self.retry.is_some_and(|time| time <= Instant::now());
        if retry {
            self.retry = None;
        }
        if retry
            || self
                .chat
                .deadline
                .is_some_and(|deadline| deadline <= self.start.elapsed())
        {
            self.draw(retry)
        }
        let wake = self
            .chat
            .deadline
            .map(|deadline| self.start + deadline)
            .into_iter()
            .chain(self.retry)
            .min();
        events.set_control_flow(wake.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}
/// Run the list window.
#[derive(argh::FromArgs)]
struct Options {
    /// run the native smoke test
    #[argh(switch)]
    smoke: bool,
    /// replay on the GPU
    #[argh(switch)]
    gpu_replay: bool,
    /// replay on the CPU
    #[argh(switch)]
    replay: bool,
    /// run a headless KDL script and write captures to OUTPUT
    #[argh(option, arg_name = "script")]
    headless: Option<std::path::PathBuf>,
    /// capture directory for --headless
    #[argh(positional)]
    output: Option<std::path::PathBuf>,
}
fn main() -> Result<(), String> {
    let options: Options = argh::from_env();
    if [
        options.smoke,
        options.gpu_replay,
        options.replay,
        options.headless.is_some(),
    ]
    .into_iter()
    .filter(|enabled| *enabled)
    .count()
        > 1
    {
        return Err("choose one run mode".into());
    }
    if let Some(script) = options.headless {
        let output = options.output.ok_or("--headless requires SCRIPT OUTPUT")?;
        #[cfg(feature = "headless")]
        return syna::headless::run_script(Chat::headless, &script, &output);
        #[cfg(not(feature = "headless"))]
        {
            let _ = (script, output);
            return Err("rebuild with --features headless".into());
        }
    }
    if options.output.is_some() {
        return Err("unexpected output directory without --headless".into());
    }
    if options.gpu_replay {
        replay::gpu();
        return Ok(());
    }
    if options.replay {
        replay::run();
        return Ok(());
    }
    let events = EventLoop::<Wake>::with_user_event().build().unwrap();
    let mut app = App {
        chat: Chat::new(100_000),
        window: None,
        adapter: None,
        worker: None,
        proxy: events.create_proxy(),
        physical: Arc::default(),
        recover: false,
        cursor: [0.; 2],
        modifiers: Modifiers::default(),
        start: Instant::now(),
        presented: false,
        smoke: options.smoke,
        hidden: false,
        retry: None,
        ime_allowed: false,
        ime_area: None,
    };
    events.run_app(&mut app).unwrap();
    if app.smoke {
        assert!(app.presented, "missing startup frame");
        assert_eq!(app.chat.list.selected(), Some(99999));
        assert!(app.chat.deadline.is_some());
        assert_eq!(
            app.chat.session.as_ref().unwrap().field.editor().text(),
            "Hello שלום مرحبا"
        );
        assert!(app.chat.caret_bounds().is_some());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit::Action;
    #[test]
    fn host_actions_match_portable_state_and_restore_saved_messages() {
        let mut chat = Chat::new(100_000);
        chat.resize(Size {
            width: 640.,
            height: 760.,
        });
        chat.action(ListAction::Focus(true));
        chat.frame(Duration::ZERO);
        let tree = accessibility::tree(&mut chat, 1.5);
        let list = tree
            .nodes
            .iter()
            .find(|(_, node)| node.scroll_y().is_some())
            .unwrap();
        let first = list.1.children()[0];
        let node = |index| {
            if index == 1 {
                &list.1
            } else {
                &tree.nodes.iter().find(|(id, _)| *id == first).unwrap().1
            }
        };
        assert_eq!(node(1).size_of_set(), Some(100_000));
        assert_eq!(node(1).children().len(), chat.list.rows().count());
        if cfg!(target_os = "macos") {
            assert_eq!(node(1).role(), accesskit::Role::Group);
            assert_eq!(node(2).role(), accesskit::Role::Button);
            assert!(
                node(2)
                    .label()
                    .unwrap()
                    .replace(['\u{2068}', '\u{2069}', ','], "")
                    .starts_with("Message 1 of 100000. Selected.")
            );
        } else {
            assert_eq!(node(1).role(), accesskit::Role::ListBox);
            assert_eq!(node(2).role(), accesskit::Role::ListBoxOption);
        }
        assert_eq!(node(2).position_in_set(), Some(0));
        assert_eq!(node(2).is_selected(), Some(true));
        assert_eq!(node(2).bounds().unwrap().y0, 102.);
        assert!(node(2).label().unwrap().contains("Sunset"));
        assert_eq!(tree.focus, first);
        chat.pointer(25., 90., true);
        chat.pointer(25., 90., false);
        assert!(chat.semantics().items[0].name.ends_with("Saved"));
        accessibility::handle(&mut chat, list.0, Action::ScrollDown);
        assert!(chat.list.selected().unwrap() > 0);
        chat.action(keyboard(&Key::Named(NamedKey::End), false).unwrap());
        chat.frame(Duration::from_secs(1));
        let end = accessibility::tree(&mut chat, 1.);
        assert_ne!(end.focus, first);
        let last = &end.nodes.iter().find(|(id, _)| *id == end.focus).unwrap().1;
        assert_eq!(last.position_in_set(), Some(99999));
        if cfg!(target_os = "macos") {
            assert!(
                last.label()
                    .unwrap()
                    .replace(['\u{2068}', '\u{2069}', ','], "")
                    .starts_with("Message 100000 of 100000.")
            );
        }
        assert_eq!(last.is_selected(), Some(true));
        accessibility::handle(&mut chat, first, Action::Focus);
        assert_eq!(chat.list.selected(), Some(99999));
        chat.action(ListAction::First);
        chat.frame(Duration::from_secs(2));
        assert!(chat.semantics().items[0].name.ends_with("Saved"));
        let current = accessibility::tree(&mut chat, 1.).focus;
        accessibility::handle(&mut chat, current, Action::Focus);
        accessibility::handle(&mut chat, current, Action::Click);
        assert!(chat.semantics().items[0].name.ends_with("Unsaved"));
        chat.action(keyboard(&Key::Named(NamedKey::Enter), false).unwrap());
        assert!(chat.semantics().items[0].name.ends_with("Saved"));
        assert!(keyboard(&Key::Named(NamedKey::Enter), true).is_none());
    }

    #[test]
    fn wrapped_rows_clip_images_and_stop_looping_under_reduced_motion() {
        let mut chat = Chat::new(100);
        chat.resize(Size {
            width: 640.,
            height: 760.,
        });
        chat.frame(Duration::ZERO);
        assert!(chat.deadline.is_some());
        chat.frame(Duration::from_secs(1));
        assert!(chat.deadline.is_some());
        let image = syna::render::cpu_frame(chat.extractor.scene(), 640, 760);
        let pixel = |x: usize, y: usize| &image.data_as_u8_slice()[(y * 640 + x) * 4..][..4];
        assert_ne!(pixel(75, 150), pixel(75, 240));
        let wide = chat.semantics().items[2].bounds.size.height;
        chat.resize(Size {
            width: 360.,
            height: 1000.,
        });
        chat.frame(Duration::from_secs(2));
        assert!(chat.semantics().items[2].bounds.size.height > wide);
        chat.ui.reduced_motion = true;
        chat.action(ListAction::Scroll(150.));
        chat.frame(Duration::from_secs(3));
        assert!(chat.deadline.is_none());
        let image = syna::render::cpu_frame(chat.extractor.scene(), 360, 1000);
        let pixel = |y: usize| &image.data_as_u8_slice()[(y * 360 + 200) * 4..][..4];
        assert_eq!(pixel(67), [11, 19, 32, 255]);
        assert_ne!(pixel(70), pixel(67));
        assert!(chat.frame(Duration::from_secs(4)).is_none());
    }
}

#[cfg(test)]
mod menu_tests {
    use super::*;
    use accesskit::{Action, Role};
    use syna::commands::Status;

    fn start() -> Chat {
        let mut chat = Chat::new(100_000);
        chat.ui.reduced_motion = true;
        chat.resize(Size {
            width: 640.,
            height: 760.,
        });
        chat.action(ListAction::Focus(true));
        chat.frame(Duration::ZERO);
        chat
    }
    fn press(chat: &mut Chat, key: NamedKey) {
        key_pressed(chat, &Key::Named(key), false, Modifiers::default());
    }

    #[test]
    fn overlay_paints_and_accepts_input_above_list_clip() {
        let mut chat = start();
        let original = chat.semantics();
        let before = syna::render::cpu_frame_scaled(chat.extractor.scene(), 960, 1140, 1.5);
        chat.context_at([220., 74.]);
        chat.frame(Duration::ZERO);
        let menu = chat.menu.unwrap();
        let bounds = chat.ui.layout.geometry(menu.root.0).unwrap().0;
        assert_eq!(bounds.y, 10.);
        assert_eq!(original.items, chat.semantics().items);
        let after = syna::render::cpu_frame_scaled(chat.extractor.scene(), 960, 1140, 1.5);
        let index = (45 * 960 + 360) * 4;
        assert_ne!(
            before.data_as_u8_slice()[index..index + 4],
            after.data_as_u8_slice()[index..index + 4]
        );
        for change in [
            PointerChange::Down(PointerButton::Primary),
            PointerChange::Up(PointerButton::Primary),
        ] {
            chat.menu_pointer([240., 30.], change, Duration::ZERO);
        }
        assert!(chat.menu.is_none());
        assert!(chat.semantics().items[0].name.ends_with("Saved"));
        chat.frame(Duration::ZERO);
        assert_eq!(chat.ui.input().focus(), Some(chat.list.root.0));
        let closed = syna::render::cpu_frame_scaled(chat.extractor.scene(), 960, 1140, 1.5);
        assert_eq!(
            before.data_as_u8_slice()[index..index + 4],
            closed.data_as_u8_slice()[index..index + 4]
        );
    }

    #[test]
    fn changing_language_keeps_menu_focus_commands_and_list_positions() {
        let mut chat = start();
        press(&mut chat, NamedKey::ContextMenu);
        chat.frame(Duration::ZERO);
        let menu = chat.menu.unwrap();
        for (caption, selection) in [
            ("Guardar", "Seleccionado"),
            ("சேமி", "தேர்ந்தெடுக்கப்பட்டது"),
            ("حفظ", "محددة"),
            ("שמירה", "נבחרה"),
            ("Save", "Selected"),
        ] {
            press(&mut chat, NamedKey::F5);
            chat.frame(Duration::ZERO);
            assert_eq!(chat.ui.input().focus(), Some(menu.buttons[0].0));
            assert_eq!(chat.ui.semantics(menu.buttons[0].0).unwrap().name, caption);
            let tree = accessibility::tree(&mut chat, 1.);
            assert!(
                tree.nodes.iter().any(|(_, node)| node.role() == Role::MenuItem && node.label() == Some(caption))
            );
            if cfg!(target_os = "macos") {
                assert!(
                    tree.nodes
                        .iter()
                        .any(|(_, node)| node.position_in_set() == Some(0)
                            && node.label().unwrap().contains(selection)),
                    "{selection}"
                );
            }
            assert_eq!(chat.run_command(chat::menu::ITEMS[1].0), Status::Disabled);
        }
    }

    #[test]
    fn menu_rechecks_disabled_commands_and_rejects_stale_accessibility_actions() {
        let mut chat = start();
        press(&mut chat, NamedKey::ContextMenu);
        chat.frame(Duration::ZERO);
        let menu = chat.menu.unwrap();
        let tree = accessibility::tree(&mut chat, 1.5);
        let entries = tree
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::MenuItem)
            .collect::<Vec<_>>();
        assert_eq!(entries.len(), 4);
        assert_eq!(tree.focus, entries[0].0);
        assert!(entries[1].1.is_disabled());
        press(&mut chat, NamedKey::ArrowDown);
        assert_eq!(chat.ui.input().focus(), Some(menu.buttons[2].0));
        press(&mut chat, NamedKey::Tab);
        assert_eq!(chat.ui.input().focus(), Some(menu.buttons[3].0));
        press(&mut chat, NamedKey::Tab);
        assert_eq!(chat.ui.input().focus(), Some(menu.buttons[0].0));
        let disabled = chat.ui.layout.geometry(menu.buttons[1].0).unwrap().0;
        for change in [
            PointerChange::Down(PointerButton::Primary),
            PointerChange::Up(PointerButton::Primary),
        ] {
            chat.menu_pointer([disabled.x + 5., disabled.y + 4.], change, Duration::ZERO);
        }
        accessibility::handle(&mut chat, entries[1].0, Action::Click);
        key_pressed(
            &mut chat,
            &Key::Character("s".into()),
            false,
            Modifiers {
                control: true,
                shift: true,
                ..Default::default()
            },
        );
        assert_eq!(chat.run_command(chat::menu::ITEMS[1].0), Status::Disabled);
        assert!(chat.menu.is_some());
        assert!(chat.semantics().items[0].name.ends_with("Unsaved"));
        press(&mut chat, NamedKey::Escape);
        assert_eq!(chat.ui.input().focus(), Some(chat.list.root.0));
        let second = tree
            .nodes
            .iter()
            .find(|(_, node)| node.position_in_set() == Some(1))
            .unwrap()
            .0;
        accessibility::handle(&mut chat, second, Action::ShowContextMenu);
        chat.frame(Duration::ZERO);
        accessibility::handle(&mut chat, entries[2].0, Action::Click);
        assert_eq!(chat.semantics().total, 100_000);
        press(&mut chat, NamedKey::Enter);
        assert!(chat.semantics().items[1].name.ends_with("Saved"));
        assert_eq!(chat.list.selected(), Some(0));
        chat.context_for(1);
        chat.frame(Duration::ZERO);
        let tree = accessibility::tree(&mut chat, 1.);
        accessibility::handle(&mut chat, tree.focus, Action::Click);
        assert!(chat.semantics().items[1].name.ends_with("Unsaved"));
        assert!(chat.menu.is_none());
    }

    #[test]
    fn outside_press_cannot_activate_a_row_and_focus_loss_cancels_capture() {
        let mut chat = start();
        chat.context_at([350., 120.]);
        chat.frame(Duration::ZERO);
        chat.menu_pointer(
            [30., 90.],
            PointerChange::Down(PointerButton::Primary),
            Duration::ZERO,
        );
        chat.pointer(30., 90., false);
        assert!(chat.menu.is_none());
        assert!(chat.semantics().items[0].name.ends_with("Unsaved"));
        key_pressed(
            &mut chat,
            &Key::Named(NamedKey::F10),
            false,
            Modifiers {
                shift: true,
                ..Default::default()
            },
        );
        chat.frame(Duration::ZERO);
        chat.menu_pointer(
            [80., 48.],
            PointerChange::Down(PointerButton::Primary),
            Duration::ZERO,
        );
        assert!(chat.ui.input().capture(0).is_some());
        chat.window_focus(false, Duration::ZERO);
        assert_eq!(chat.ui.input().focus(), None);
        chat.frame(Duration::ZERO);
        assert!(chat.ui.input().capture(0).is_none());
        assert!(chat.menu.is_none());
        assert!(!chat.semantics().focused);
    }

    #[test]
    fn anchored_menu_clamps_tracks_scroll_and_dies_with_owner() {
        let mut chat = start();
        let persistent_edges = chat.ui.world.binding_stats().edges - chat.list.rows().count();
        chat.context_at([639., 759.]);
        chat.frame(Duration::ZERO);
        let menu = chat.menu.unwrap();
        let bounds = chat.ui.layout.geometry(menu.root.0).unwrap().0;
        assert_eq!(bounds.x + bounds.size.width, 640.);
        assert_eq!(bounds.y + bounds.size.height, 760.);
        chat.resize(Size {
            width: 360.,
            height: 500.,
        });
        chat.frame(Duration::ZERO);
        assert!(chat.menu.is_none());
        assert!(!chat.ui.world.contains(menu.root.0));
        chat.context_at([350., 175.]);
        chat.frame(Duration::ZERO);
        let menu = chat.menu.unwrap();
        let bounds = chat.ui.layout.geometry(menu.root.0).unwrap().0;
        assert_eq!(bounds.x + bounds.size.width, 360.);
        chat.action(ListAction::Scroll(20.));
        chat.frame(Duration::ZERO);
        assert_eq!(
            chat.ui.layout.geometry(menu.root.0).unwrap().0.y,
            bounds.y - 20.
        );
        press(&mut chat, NamedKey::Delete);
        chat.frame(Duration::ZERO);
        assert_eq!(chat.list.selected(), Some(1));
        assert_eq!(chat.semantics().total, 99_999);
        let tree = accessibility::tree(&mut chat, 1.);
        let first = &tree
            .nodes
            .iter()
            .find(|(_, node)| node.position_in_set() == Some(0))
            .unwrap()
            .1;
        assert_eq!(first.position_in_set(), Some(0));
        if cfg!(target_os = "macos") {
            assert!(
                first
                    .label()
                    .unwrap()
                    .replace(['\u{2068}', '\u{2069}', ','], "")
                    .starts_with("Message 1 of 99999.")
            );
        }
        assert!(!chat.ui.world.contains(menu.root.0));
        assert!(chat.menu.is_none());
        assert_eq!(chat.ui.input().scope(), None);
        assert_eq!(
            chat.ui.world.binding_stats().edges,
            persistent_edges + chat.list.rows().count()
        );
        chat.context_for(1);
        chat.frame(Duration::ZERO);
        chat.action(ListAction::Scroll(10000.));
        chat.frame(Duration::ZERO);
        assert!(chat.menu.is_none());
        assert!(chat.semantics().focused);
    }
}

#[cfg(test)]
mod editing_tests;
