extern crate alloc;
mod reader;
mod replay;

use accesskit_winit::{Adapter, WindowEvent as AccessEvent};
use alloc::sync::Arc;
use core::{
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};
use reader::Reader;
use std::time::Instant;
use syna::{
    Size,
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

struct App {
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
    presented: bool,
    hidden: bool,
    retry: Option<Instant>,
    resized: bool,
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
        self.reader.resize(Size {
            width: logical.width,
            height: logical.height,
        });
        let delta = self.reader.frame();
        self.adapter
            .as_mut()
            .unwrap()
            .update_if_active(|| self.reader.tree(scale));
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
        let smoke = self.smoke;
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
                } else if smoke && scene.items()[0].bounds.size.width == 520. {
                    let _ = display.send_event(Wake::Finish);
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
                    self.reader.scroll(175.);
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
            Wake::Access(AccessEvent::InitialTreeRequested) => self.draw(false),
            Wake::Access(AccessEvent::ActionRequested(request)) => {
                self.reader.access(request.target, request.action);
                self.draw(false);
            }
            Wake::Timeout => self.shutdown(),
            Wake::Finish => {
                self.resized = true;
                self.shutdown()
            }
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
            WindowEvent::RedrawRequested | WindowEvent::ScaleFactorChanged { .. } => {
                return self.draw(true);
            }
            WindowEvent::Resized(_) => return self.draw(true),
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                if let Key::Named(key) = event.logical_key {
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
                }
            }
            WindowEvent::MouseWheel { delta, .. } => self.reader.scroll(match delta {
                MouseScrollDelta::LineDelta(_, lines) => -lines * 44.,
                MouseScrollDelta::PixelDelta(point) => -point.to_logical::<f32>(scale).y,
            }),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position.to_logical::<f32>(scale).into();
                return;
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } if state.is_pressed() => self.reader.click(self.cursor),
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
    let argument = std::env::args().nth(1);
    let source = match argument.as_deref() {
        Some("--gpu-replay") => return replay::run(true),
        Some("--replay") => return replay::run(false),
        Some("--smoke") | None => SAMPLE.to_owned(),
        Some(path) => {
            std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{path} {error}"))
        }
    };
    let events = EventLoop::<Wake>::with_user_event().build().unwrap();
    let mut app = App {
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
        smoke: argument.as_deref() == Some("--smoke"),
        hidden: false,
        retry: None,
        resized: false,
    };
    events.run_app(&mut app).unwrap();
    if app.smoke {
        assert!(app.presented, "missing startup frame");
        assert!(app.resized, "missing resize");
    }
}
