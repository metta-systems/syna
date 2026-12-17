extern crate alloc;
mod accessibility;
mod chat;
mod landscape;
mod replay;

use accesskit_winit::{Adapter, WindowEvent as AccessEvent};
use alloc::sync::Arc;
use chat::Chat;
use core::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use std::time::Instant;
use syna::{
    ListAction, Size,
    render::{Event, OfferError, Worker},
    wgpu::Gpu,
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event::{MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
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
impl From<accesskit_winit::Event> for Wake {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Access(event.window_event)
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

struct App {
    chat: Chat,
    window: Option<Arc<Window>>,
    worker: Option<Worker>,
    adapter: Option<Adapter>,
    proxy: EventLoopProxy<Wake>,
    physical: Arc<AtomicU64>,
    recover: bool,
    cursor: [f32; 2],
    start: Instant,
    smoke: bool,
    presented: bool,
    hidden: bool,
    retry: Option<Instant>,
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
        self.adapter
            .as_mut()
            .unwrap()
            .update_if_active(|| accessibility::tree(self.chat.semantics(), scale));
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
                        .with_title("Syna  /  Field notes")
                        .with_visible(false)
                        .with_inner_size(LogicalSize::new(640, 760))
                        .with_min_inner_size(LogicalSize::new(340, 300)),
                )
                .unwrap(),
        );
        self.adapter = Some(Adapter::with_event_loop_proxy(
            events,
            &window,
            self.proxy.clone(),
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
            Wake::Access(AccessEvent::InitialTreeRequested) => self.draw(false),
            Wake::Access(AccessEvent::ActionRequested(request)) => {
                if let Some(action) = accessibility::route(request.target, request.action) {
                    self.chat.action(action);
                    self.draw(false);
                }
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
        self.adapter.as_mut().unwrap().process_event(window, &event);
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
            WindowEvent::Focused(focused) => self.chat.action(ListAction::Focus(focused)),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                if let Some(action) = keyboard(&event.logical_key, event.repeat) {
                    self.chat.action(action)
                } else {
                    return;
                }
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position.to_logical::<f32>(scale).into();
                return;
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => self
                .chat
                .pointer(self.cursor[0], self.cursor[1], state.is_pressed()),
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
fn main() {
    let argument = std::env::args().nth(1);
    if argument.as_deref() == Some("--gpu-replay") {
        return replay::gpu();
    }
    if argument.as_deref() == Some("--replay") {
        return replay::run();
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
        start: Instant::now(),
        presented: false,
        smoke: argument.as_deref() == Some("--smoke"),
        hidden: false,
        retry: None,
    };
    events.run_app(&mut app).unwrap();
    if app.smoke {
        assert!(app.presented, "missing startup frame");
        assert_eq!(app.chat.list.selected(), Some(99999));
        assert!(app.chat.deadline.is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use accesskit::{Action, NodeId};
    #[test]
    fn host_actions_match_portable_state_and_restore_saved_messages() {
        let mut chat = Chat::new(100_000);
        chat.resize(Size {
            width: 640.,
            height: 760.,
        });
        chat.action(ListAction::Focus(true));
        chat.frame(Duration::ZERO);
        let tree = accessibility::tree(chat.semantics(), 1.5);
        let node = |id| {
            &tree
                .nodes
                .iter()
                .find(|(target, _)| *target == NodeId(id))
                .unwrap()
                .1
        };
        assert_eq!(node(1).size_of_set(), Some(100_000));
        assert_eq!(node(2).position_in_set(), Some(0));
        assert_eq!(node(2).is_selected(), Some(true));
        assert_eq!(node(2).bounds().unwrap().y0, 102.);
        assert!(node(2).label().unwrap().contains("Sunset"));
        assert_eq!(tree.focus, NodeId(2));
        chat.pointer(25., 90., true);
        chat.pointer(25., 90., false);
        assert!(chat.semantics().items[0].name.ends_with("Saved"));
        chat.action(accessibility::route(NodeId(1), Action::ScrollDown).unwrap());
        assert!(chat.list.selected().unwrap() > 0);
        chat.action(keyboard(&Key::Named(NamedKey::End), false).unwrap());
        chat.frame(Duration::from_secs(1));
        let end = accessibility::tree(chat.semantics(), 1.);
        assert_eq!(end.focus, NodeId(100001));
        let last = &end.nodes.iter().find(|(id, _)| *id == end.focus).unwrap().1;
        assert_eq!(last.position_in_set(), Some(99999));
        assert_eq!(last.is_selected(), Some(true));
        chat.action(accessibility::route(NodeId(2), Action::Focus).unwrap());
        chat.frame(Duration::from_secs(2));
        assert!(chat.semantics().items[0].name.ends_with("Saved"));
        chat.action(accessibility::route(NodeId(2), Action::Click).unwrap());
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
