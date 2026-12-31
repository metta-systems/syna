//! UI-thread surfaces with CPU fallback for native views. Each display tick drains the portable
//! looper. Clean frames leave the caller's premultiplied RGBA buffer untouched.
use {
    super::{Application, Event, MemoryClipboard, Scroll, Viewport, Window},
    alloc::{boxed::Box, collections::BTreeMap},
    core::{
        cell::RefCell,
        sync::atomic::{AtomicI64, Ordering},
    },
    std::time::Instant,
    syna_core::Size,
    syna_input::{Button, PointerChange},
    syna_scene::Scene,
};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[repr(i32)]
pub enum Status {
    Invalid = -1,
    Idle = 0,
    Drawn = 1,
    Closed = 2,
}

enum Command<'a> {
    Active(bool),
    Touch(PointerChange, [f32; 2]),
    Scroll([f32; 2]),
    Tick(i32, i32, f32, &'a mut dyn FnMut(&Scene) -> bool),
    Presented,
    Close,
}

type Client = Box<dyn FnMut(Command<'_>) -> Status>;

std::thread_local! {
    static CLIENTS: RefCell<BTreeMap<i64, Client>> = const { RefCell::new(BTreeMap::new()) };
}

struct Surface<A: Application> {
    window: Window<A>,
    clipboard: MemoryClipboard,
    scene: Scene,
    start: Instant,
    active: bool,
    viewport: Option<Viewport>,
    needs_draw: bool,
    pending: bool,
    pressed: Option<[f32; 2]>,
}

/// Create one window on the current thread. Stale and wrong-thread IDs fail
/// without dereferencing application pointers supplied by native code.
pub fn mount(app: impl Application + 'static) -> i64 {
    static NEXT: AtomicI64 = AtomicI64::new(1);
    let id = NEXT.fetch_add(1, Ordering::Relaxed);
    let mut surface = Surface {
        window: Window::new(app, || {}),
        clipboard: MemoryClipboard::default(),
        scene: Scene::default(),
        start: Instant::now(),
        active: false,
        viewport: None,
        needs_draw: false,
        pending: false,
        pressed: None,
    };
    CLIENTS.with_borrow_mut(|clients| {
        clients.insert(id, Box::new(move |command| surface.handle(command)))
    });
    id
}

fn send(id: i64, command: Command<'_>) -> Status {
    CLIENTS.with(|clients| {
        let Ok(mut clients) = clients.try_borrow_mut() else {
            return Status::Invalid;
        };
        let Some(client) = clients.get_mut(&id) else {
            return Status::Invalid;
        };
        client(command)
    })
}

pub fn close(id: i64) {
    if let Some(mut client) = CLIENTS.with_borrow_mut(|clients| clients.remove(&id)) {
        client(Command::Close);
    }
}

pub fn active(id: i64, active: bool) {
    send(id, Command::Active(active));
}

/// Single primary pointer in logical coordinates. Native phases are
/// 0 down, 1 up, 2 move, 3 cancel.
pub fn touch(id: i64, phase: i32, x: f32, y: f32) {
    if !x.is_finite() || !y.is_finite() {
        return;
    }
    let change = match phase {
        0 => PointerChange::Down(Button::Primary),
        1 => PointerChange::Up(Button::Primary),
        2 => PointerChange::Move,
        3 => PointerChange::Cancel,
        _ => return,
    };
    send(id, Command::Touch(change, [x, y]));
}

/// Forward native scrolling in logical pixels, with positive Y moving content down.
pub fn scroll(id: i64, delta: [f32; 2]) {
    if delta.iter().all(|value| value.is_finite()) && delta != [0., 0.] {
        send(id, Command::Scroll(delta));
    }
}

/// Call after the native view accepts the last drawn buffer.
pub fn presented(id: i64) {
    send(id, Command::Presented);
}

pub fn tick(id: i64, width: i32, height: i32, scale: f32, pixels: &mut [u8]) -> Status {
    if (width as i64 * height as i64).checked_mul(4) != Some(pixels.len() as i64) {
        return Status::Invalid;
    }
    tick_with(id, width, height, scale, |scene| {
        let image = syna_render::cpu_frame_scaled(scene, width as u16, height as u16, scale);
        pixels.copy_from_slice(image.data_as_u8_slice());
        true
    })
}

/// Present the sampled scene directly on the UI thread. Return false to retry
/// the retained scene on the next tick, including a switch to CPU rendering.
/// Only acknowledge a Drawn frame with [presented].
pub fn tick_with(
    id: i64,
    width: i32,
    height: i32,
    scale: f32,
    mut draw: impl FnMut(&Scene) -> bool,
) -> Status {
    send(id, Command::Tick(width, height, scale, &mut draw))
}

impl<A: Application> Surface<A> {
    fn event(&mut self, event: Event) {
        self.window
            .event(event, self.start.elapsed(), &mut self.clipboard);
    }

    fn pointer(&mut self, change: PointerChange, position: [f32; 2]) {
        self.pressed = match change {
            PointerChange::Down(_) if self.pressed.is_none() => Some(position),
            PointerChange::Move if self.pressed.is_some() => Some(position),
            PointerChange::Up(_) | PointerChange::Cancel if self.pressed.is_some() => None,
            _ => return,
        };
        self.event(Event::Pointer {
            id: 1,
            kind: syna_input::PointerKind::Touch {
                pressure: None,
                contact: None,
            },
            position,
            change,
            modifiers: Default::default(),
        });
    }

    fn cancel(&mut self) {
        if let Some(position) = self.pressed {
            self.pointer(PointerChange::Cancel, position);
        }
    }

    fn handle(&mut self, command: Command<'_>) -> Status {
        match command {
            Command::Close => {
                self.cancel();
                self.event(Event::Closing);
                return Status::Closed;
            }
            Command::Active(active) if self.active != active => {
                self.active = active;
                if !active {
                    self.cancel();
                }
                if self.viewport.is_some() {
                    self.event(Event::Occluded(!active));
                    self.event(Event::Focus(active));
                }
            }
            Command::Touch(change, position) if self.active && self.viewport.is_some() => {
                self.pointer(change, position)
            }
            Command::Scroll(delta) if self.active && self.viewport.is_some() => {
                self.cancel();
                self.event(Event::Scroll(Scroll::Pixels(delta)));
            }
            Command::Presented if core::mem::take(&mut self.pending) => {
                self.event(Event::Presented(self.scene.epoch))
            }
            Command::Tick(width, height, scale, draw) if self.active => {
                return self.draw(width, height, scale, draw);
            }
            _ => {}
        }
        Status::Idle
    }

    fn draw(
        &mut self,
        width: i32,
        height: i32,
        scale: f32,
        draw: &mut dyn FnMut(&Scene) -> bool,
    ) -> Status {
        if !(1..=65535).contains(&width)
            || !(1..=65535).contains(&height)
            || !(0.1..=16.).contains(&scale)
            || i64::from(width) * i64::from(height) > 4096 * 4096
        {
            return Status::Invalid;
        }
        let viewport = Viewport {
            size: Size {
                width: width as f32 / scale,
                height: height as f32 / scale,
            },
            scale: scale.into(),
        };
        if self.viewport != Some(viewport) {
            self.cancel();
            let first = self.viewport.replace(viewport).is_none();
            self.event(Event::Viewport(viewport));
            if first {
                self.event(Event::Focus(true));
            }
        }
        let now = self.start.elapsed();
        if self.window.pending() {
            self.window.dispatch(now, &mut self.clipboard);
        }
        if self.window.closing() {
            return Status::Closed;
        }
        if self.window.due(now) {
            if let Some(transaction) = self.window.frame(now, &mut self.clipboard).transaction {
                if self.scene.apply(&transaction).is_err() {
                    return Status::Invalid;
                }
                self.window.app.extractor().retire_through(self.scene.epoch);
            }
        } else if !self.needs_draw {
            return Status::Idle;
        }
        let sample = self.scene.sample(now);
        self.needs_draw = sample.is_some();
        let scene = sample.as_ref().map_or(&self.scene, |(frame, _)| frame);
        if !draw(scene) {
            self.needs_draw = true;
            return Status::Idle;
        }
        if let Some(presentation) = self.window.app.presentation() {
            presentation.publish(scene);
            presentation.acknowledge();
        }
        self.pending = true;
        Status::Drawn
    }
}
