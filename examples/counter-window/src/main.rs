mod counter;
use counter::Counter;
use std::{sync::Arc, time::Instant};
use syna_render::{Event, Worker, cpu_frame};
use syna_scene::Scene;
use syna_wgpu::Gpu;
use winit::{
    application::ApplicationHandler,
    dpi::PhysicalSize,
    event::{ElementState, MouseButton, WindowEvent},
    event_loop::{ActiveEventLoop, EventLoop, EventLoopProxy},
    keyboard::{Key, NamedKey},
    window::{Window, WindowId},
};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;

fn check_pixels(pixels: &[u8]) {
    let pixel = |x: usize, y: usize| &pixels[(y * WIDTH as usize + x) * 4..][..4];
    assert_eq!(pixel(0, 0), [16, 22, 30, 255]);
    assert_eq!(pixel(440, 140), [32, 44, 59, 255]); // clipped blue rectangle
    let overlap = pixel(400, 140);
    for (actual, expected) in overlap.iter().zip([72, 185, 222, 255]) {
        assert!(
            actual.abs_diff(expected) <= 2,
            "unexpected blend {overlap:?}"
        );
    }
    assert!(
        (163..179).any(|y| (198..262).any(|x| pixel(x, y)[0] > 160)),
        "missing glyphs"
    );
}
fn replay(gpu: bool) -> Result<(), String> {
    let mut counter = Counter::default();
    let mut scene = Scene::default();
    let mut renderer = if gpu {
        Some(Gpu::offscreen(WIDTH, HEIGHT)?)
    } else {
        None
    };
    for count in [0, 1, 1] {
        let Some(transaction) = counter.update(count, WIDTH, HEIGHT) else {
            assert_eq!(scene.epoch, 2);
            println!("idle, no submission");
            continue;
        };
        let damage = scene.apply(&transaction).unwrap();
        assert_eq!(&scene, counter.extractor.scene());
        println!("label {:?}", scene.items()[5].bounds);
        let start = Instant::now();
        let pixels = cpu_frame(&scene, WIDTH as u16, HEIGHT as u16);
        let elapsed = start.elapsed();
        check_pixels(pixels.data_as_u8_slice());
        if std::env::args().nth(1).as_deref() == Some("--record") {
            std::fs::write(
                format!("target/counter-{}.png", scene.epoch),
                pixels.into_png().unwrap(),
            )
            .map_err(|error| error.to_string())?;
        }
        println!(
            "epoch {} journal {} bytes, CPU {:?}",
            scene.epoch,
            transaction.bytes(),
            elapsed
        );
        if let Some(renderer) = &mut renderer {
            let start = Instant::now();
            renderer.draw(&scene, Some(&damage))?;
            println!("GPU submit and wait {:?}", start.elapsed());
            let retained = renderer.readback()?;
            check_pixels(&retained);
            renderer.draw(&scene, None)?;
            assert!(
                renderer.readback()? == retained,
                "retained frame differs from full redraw"
            );
        }
    }
    counter.mixed_heading();
    let width = 188;
    let journal = counter.update(1, width, HEIGHT).unwrap();
    let damage = scene.apply(&journal).unwrap();
    assert_eq!(&scene, counter.extractor.scene());
    let pixels = cpu_frame(&scene, width as u16, HEIGHT as u16);
    let ink = |data: &[u8]| {
        let mut points = Vec::new();
        for y in 110usize..162 {
            for x in 0..width as usize {
                let index = (y * width as usize + x) * 4;
                if data[index + 1] > 130 {
                    assert!((38..150).contains(&x), "ink outside text clip");
                    points.push((x, y));
                }
            }
        }
        assert!(points.iter().any(|&(_, y)| y > 130), "missing second line");
        points
    };
    let cpu_ink = ink(pixels.data_as_u8_slice());
    if let Some(renderer) = &mut renderer {
        renderer.resize(width, HEIGHT);
        renderer.draw(&scene, Some(&damage))?;
        let gpu_ink = ink(&renderer.readback()?);
        for (reference, other) in [(&gpu_ink, &cpu_ink), (&cpu_ink, &gpu_ink)] {
            assert!(
                reference.iter().all(|&(x, y)| other
                    .iter()
                    .any(
                        |&(other_x, other_y)| x.abs_diff(other_x) <= 1 && y.abs_diff(other_y) <= 1
                    )),
                "glyph coverage drift"
            );
        }
    }
    Ok(())
}

enum Action {
    Credit,
    Increment,
    Resize,
    Minimize,
    Restore,
    Finish,
    Stopped,
}
struct App {
    proxy: EventLoopProxy<Action>,
    window: Option<Arc<Window>>,
    worker: Option<Worker>,
    counter: Counter,
    count: u64,
    recover: bool,
    hidden: bool,
}
impl App {
    // Window-backed resources can require main-thread callbacks during drop.
    fn shutdown(&mut self) {
        if let Some(worker) = self.worker.take() {
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                drop(worker);
                let _ = proxy.send_event(Action::Stopped);
            });
        }
    }

    fn send(&mut self, expose: bool) {
        let size = self.window.as_ref().unwrap().inner_size();
        if self.hidden || size.width == 0 || size.height == 0 {
            return;
        }
        let transaction = self.counter.update(self.count, size.width, size.height);
        if self.recover {
            return;
        }
        let worker = self.worker.as_mut().unwrap();
        if let Some(transaction) = transaction {
            self.recover = worker.offer(transaction).is_err();
        } else if expose {
            worker.request_redraw();
        }
    }
}
impl ApplicationHandler<Action> for App {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_title("Syna · Counter")
                        .with_inner_size(PhysicalSize::new(WIDTH, HEIGHT)),
                )
                .unwrap(),
        );
        let size = window.inner_size();
        let mut extent = (size.width.max(1), size.height.max(1));
        let smoke = std::env::args().nth(1).as_deref() == Some("--smoke");
        let mut gpu =
            Gpu::window(window.clone(), extent.0, extent.1).expect("initialize Vello surface");
        let proxy = self.proxy.clone();
        let worker = Worker::spawn_with_retirement(
            2,
            2 * 1024 * 1024,
            move || {
                let _ = proxy.send_event(Action::Credit);
            },
            move |scene, damage, _| {
                let bounds = scene.items()[0].bounds;
                let next = (bounds.size.width as u32, bounds.size.height as u32);
                if extent != next {
                    gpu.resize(next.0, next.1);
                    extent = next;
                }
                let retired = gpu.draw(scene, Some(damage))?;
                if smoke {
                    println!("Rendered epoch {} at {extent:?}", scene.epoch);
                }
                Ok(retired)
            },
        );
        if smoke {
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                for action in [
                    Action::Increment,
                    Action::Resize,
                    Action::Minimize,
                    Action::Increment,
                    Action::Restore,
                    Action::Finish,
                ] {
                    std::thread::sleep(std::time::Duration::from_millis(650));
                    if proxy.send_event(action).is_err() {
                        break;
                    }
                }
            });
        }
        self.window = Some(window);
        self.worker = Some(worker);
        self.send(true);
    }
    fn user_event(&mut self, events: &ActiveEventLoop, action: Action) {
        if matches!(action, Action::Stopped) {
            events.exit();
            return;
        }
        if self.worker.is_none() {
            return;
        }
        let window = self.window.as_ref().unwrap();
        match action {
            Action::Credit | Action::Stopped => {}
            Action::Increment => {
                self.count += 1;
                self.send(false);
            }
            Action::Resize => {
                let _ = window.request_inner_size(PhysicalSize::new(720, 420));
            }
            Action::Minimize => window.set_minimized(true),
            Action::Restore => {
                window.set_minimized(false);
                window.request_redraw();
            }
            Action::Finish => {
                assert_eq!(self.count, 2);
                assert!(!self.hidden && !self.recover);
                assert_eq!(self.worker.as_ref().unwrap().queued(), 0);
                println!(
                    "Restored at {:?}, count {}, epoch {}",
                    window.inner_size(),
                    self.count,
                    self.counter.extractor.scene().epoch
                );
                self.shutdown();
                return;
            }
        }
        let worker = self.worker.as_mut().unwrap();
        while let Some(event) = worker.poll() {
            match event {
                Event::Retired { through } => self.counter.extractor.retire_through(through),
                Event::Failed(error) => {
                    eprintln!("{error}");
                    self.shutdown();
                    return;
                }
                Event::Applied { result: Err(_), .. } => self.recover = true,
                _ => {}
            }
        }
        if self.recover && worker.queued() == 0 {
            self.recover = worker
                .offer(self.counter.extractor.scene().snapshot())
                .is_err();
        }
    }
    fn window_event(&mut self, _events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        if self.worker.is_none() {
            return;
        }
        match event {
            WindowEvent::CloseRequested => self.shutdown(),
            WindowEvent::Occluded(hidden) => {
                self.hidden = hidden;
                if !hidden {
                    self.send(true)
                }
            }
            WindowEvent::Resized(_) | WindowEvent::RedrawRequested => self.send(true),
            WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            } => {
                self.count += 1;
                self.send(false)
            }
            WindowEvent::KeyboardInput { event, .. } if event.state.is_pressed() => {
                match event.logical_key {
                    Key::Named(NamedKey::Space) => {
                        self.count += 1;
                        self.send(false)
                    }
                    Key::Named(NamedKey::Escape) => self.shutdown(),
                    _ => {}
                }
            }
            _ => {}
        }
    }
}
fn main() -> Result<(), String> {
    match std::env::args().nth(1).as_deref() {
        Some("--cpu" | "--record") => return replay(false),
        Some("--offscreen") => return replay(true),
        _ => {}
    }
    let events = EventLoop::with_user_event()
        .build()
        .map_err(|error| error.to_string())?;
    let mut app = App {
        proxy: events.create_proxy(),
        window: None,
        worker: None,
        counter: Counter::default(),
        count: 0,
        recover: false,
        hidden: false,
    };
    events.run_app(&mut app).map_err(|error| error.to_string())
}
#[test]
fn cpu_replay() {
    replay(false).unwrap()
}

#[test]
fn recorded_frames_survive_a_rejected_delta() {
    use std::io::Cursor;
    use syna_scene::{Error, Op};
    let mut counter = Counter::default();
    let mut consumer = Scene::default();
    let frames = [
        include_bytes!("../../../doc/agentic/plan/07-reference/counter-1.png").as_slice(),
        include_bytes!("../../../doc/agentic/plan/07-reference/counter-2.png").as_slice(),
    ];
    let trace = include_str!("../../../doc/agentic/plan/07-reference/counter.csv");
    for row in trace.lines().skip(1) {
        let values: Vec<_> = row
            .split(',')
            .take(8)
            .map(|field| field.parse::<u32>().unwrap())
            .collect();
        let [width, height, count, epoch, x, y, label_width, label_height] = values[..] else {
            panic!("bad reference")
        };
        if let Some(mut journal) = counter.update(count.into(), width, height) {
            if epoch == 2 {
                let previous = consumer.clone();
                journal.ops.push(Op::Release(1));
                assert_eq!(consumer.apply(&journal), Err(Error::Resource));
                assert_eq!(consumer, previous);
                consumer
                    .apply(&counter.extractor.scene().snapshot())
                    .unwrap();
            } else {
                consumer.apply(&journal).unwrap();
            }
        }
        assert_eq!(consumer.epoch, u64::from(epoch));
        let bounds = consumer.items()[5].bounds;
        assert_eq!(
            [bounds.x, bounds.y, bounds.size.width, bounds.size.height],
            [x, y, label_width, label_height].map(|value| value as f32)
        );
        let expected =
            vello_cpu::Pixmap::from_png(Cursor::new(frames[epoch as usize - 1])).unwrap();
        let actual = cpu_frame(&consumer, width as u16, height as u16);
        let reference = expected.data_as_u8_slice();
        assert_eq!(actual.data_as_u8_slice().len(), reference.len());
        // Allow minor coverage rounding differences across SIMD implementations.
        assert!(
            actual
                .data_as_u8_slice()
                .iter()
                .zip(reference)
                .all(|(left, right)| left.abs_diff(*right) <= 2)
        );
    }
}
