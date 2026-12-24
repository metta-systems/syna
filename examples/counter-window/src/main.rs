extern crate alloc;

mod counter;
mod damage;
mod widgets;

use widgets::WidgetCounter;

mod input;

use {
    alloc::sync::Arc,
    core::sync::atomic::{AtomicU64, Ordering},
    counter::Counter,
    input::HostInput,
    std::time::Instant,
    syna::{
        input::{Input, Key},
        render::{Event, OfferError, Worker, cpu_frame},
        scene::Scene,
        wgpu::Gpu,
    },
    winit::{
        application::ApplicationHandler,
        dpi::LogicalSize,
        event::WindowEvent,
        event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
        window::{Window, WindowId},
    },
};

const WIDTH: u32 = 640;
const HEIGHT: u32 = 360;

// Keep both counter implementations from embedding separate copies of the fonts.
#[inline(never)]
fn counter_text() -> syna::text::Text {
    let fonts: [Arc<[u8]>; 2] = [
        epaint_default_fonts::HACK_REGULAR.into(),
        dejavu::sans::regular().into(),
    ];
    syna::text::Text::new(fonts, 2 * 1024 * 1024).unwrap()
}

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

fn replay(gpu: bool, record: bool) -> Result<(), String> {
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
        if record {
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
    FirstDraw,
    Presented,
    Retry,
    Replay,
    Minimum,
    Resize,
    Minimize,
    Restore,
    Finish,
    Stopped,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct ClientBounds {
    min: LogicalSize<f64>,
    max: Option<LogicalSize<f64>>,
}

impl ClientBounds {
    fn new(size: syna::core::WindowSize) -> Self {
        let min = LogicalSize::new(
            f64::from(size.minimum.width.ceil().min(size.maximum.width)),
            f64::from(size.minimum.height.ceil().min(size.maximum.height)),
        );
        let max = size.maximum;
        // Winit accepts a pair or no maximum. Keep a single open axis
        // effectively unrestricted when its sibling has a finite bound.
        let max = (max.width.is_finite() || max.height.is_finite()).then(|| {
            LogicalSize::new(
                f64::from(max.width.min(f32::MAX).floor()).max(min.width),
                f64::from(max.height.min(f32::MAX).floor()).max(min.height),
            )
        });
        Self { min, max }
    }

    fn attributes(self, preferred: syna::core::Size) -> winit::window::WindowAttributes {
        let mut attributes = Window::default_attributes()
            .with_min_inner_size(self.min)
            .with_inner_size(LogicalSize::new(preferred.width, preferred.height));
        if let Some(max) = self.max {
            attributes = attributes.with_max_inner_size(max);
        }
        attributes
    }

    fn apply(self, window: &Window, previous: Option<Self>) {
        if previous == Some(self) {
            return;
        }
        // Remove a conflicting old cap before raising the minimum.
        let conflict = previous
            .and_then(|old| old.max)
            .is_some_and(|max| self.min.width > max.width || self.min.height > max.height);
        if conflict {
            window.set_max_inner_size(None::<LogicalSize<f64>>);
        }
        if previous.is_none_or(|old| old.min != self.min) {
            window.set_min_inner_size(Some(self.min));
        }
        if previous.is_none_or(|old| old.max != self.max) {
            window.set_max_inner_size(self.max);
        }
    }
}

struct App {
    proxy: EventLoopProxy<Action>,
    window: Option<Arc<Window>>,
    limits: Option<ClientBounds>,
    worker: Option<Worker>,
    counter: WidgetCounter,
    recover: bool,
    snapshot_epoch: Option<u64>,
    commands: syna::render::AnimationCommands,
    smoke: bool,
    hidden: bool,
    presented: bool,
    start: Instant,
    next_frame: Option<Instant>,
    input: HostInput,
    physical: Arc<AtomicU64>,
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

    fn route(&mut self, event: &syna::input::Event) {
        if matches!(
            event.input,
            Input::Key {
                key: Key::Escape,
                pressed: true,
                ..
            }
        ) {
            self.shutdown();
            return;
        }
        self.counter.input(event);
        self.send(false);
    }

    fn submit(&mut self, journal: syna::scene::Transaction) {
        let snapshot = journal.base.is_none().then_some(journal.epoch);
        match self.worker.as_mut().unwrap().offer(journal) {
            Ok(()) => {
                self.recover = false;
                if snapshot.is_some() {
                    self.snapshot_epoch = snapshot;
                }
            }
            Err(OfferError::Busy(_)) => self.recover = true,
            Err(error) => {
                eprintln!("Cannot submit render transaction: {error}");
                self.shutdown();
            }
        }
    }

    fn send(&mut self, expose: bool) {
        let window = self.window.as_ref().unwrap();
        let physical = window.inner_size();
        let size = physical.to_logical::<f32>(window.scale_factor());
        if self.hidden || size.width == 0. || size.height == 0. {
            self.next_frame = None;
            return;
        }
        self.physical.store(
            (u64::from(physical.width) << 32) | u64::from(physical.height),
            Ordering::Relaxed,
        );
        let (stats, transaction) =
            self.counter
                .update_at(size.width, size.height, self.start.elapsed());
        self.next_frame = stats
            .next_deadline
            .and_then(|deadline| self.start.checked_add(deadline));
        let limits = ClientBounds::new(self.counter.window_size());
        limits.apply(window, self.limits);
        self.limits = Some(limits);
        if let Some(journal) = &transaction
            && let Err(error) = self
                .commands
                .record(journal, self.worker.as_ref().unwrap().staging_limit())
        {
            eprintln!("{error}");
            self.shutdown();
            return;
        }
        if self.recover {
            return;
        }
        if let Some(transaction) = transaction {
            self.submit(transaction);
        } else if expose {
            self.worker.as_mut().unwrap().request_redraw();
        }
    }
}

impl ApplicationHandler<Action> for App {
    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if self.worker.is_none() || self.hidden {
            events.set_control_flow(ControlFlow::Wait);
            return;
        }
        let now = Instant::now();
        if let Some(due) = self.next_frame
            && due <= now
        {
            let before = self.counter.extractor.scene().epoch;
            self.send(false);
            if self.smoke {
                println!(
                    "animation_us,{}, {}, {}",
                    (now - self.start).as_micros(),
                    (now - due).as_micros(),
                    self.counter.extractor.scene().epoch - before
                );
            }
        }
        events.set_control_flow(
            self.next_frame
                .map_or(ControlFlow::Wait, ControlFlow::WaitUntil),
        );
    }

    fn suspended(&mut self, events: &ActiveEventLoop) {
        self.hidden = true;
        self.next_frame = None;
        events.set_control_flow(ControlFlow::Wait);
    }

    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            self.hidden = false;
            if self.worker.is_some() {
                self.send(true);
            }
            return;
        }
        let sizing = self.counter.window_size();
        let limits = ClientBounds::new(sizing);
        self.limits = Some(limits);
        let window = Arc::new(
            events
                .create_window(
                    limits
                        .attributes(sizing.preferred)
                        .with_visible(false)
                        .with_title("Syna · Counter"),
                )
                .unwrap(),
        );
        let size = window.inner_size();
        let mut extent = (size.width.max(1), size.height.max(1));
        let smoke = self.smoke;
        if smoke {
            let refresh = window
                .current_monitor()
                .and_then(|monitor| monitor.refresh_rate_millihertz());
            println!("Monitor refresh (mHz): {refresh:?}");
        }
        let mut gpu =
            Gpu::window(window.clone(), extent.0, extent.1).expect("initialize Vello surface");
        let proxy = self.proxy.clone();
        let physical = self.physical.clone();
        let display = proxy.clone();
        let mut first_draw = true;
        let mut awaiting_presentation = true;
        let worker = Worker::spawn_with_retirement(
            2,
            2 * 1024 * 1024,
            move || {
                let _ = proxy.send_event(Action::Credit);
            },
            move |scene, damage, _| {
                let bounds = scene.items()[0].bounds;
                let size = physical.load(Ordering::Relaxed);
                let next = ((size >> 32) as u32, size as u32);
                if extent != next {
                    gpu.resize(next.0, next.1);
                    gpu.size_surface(next.0, next.1);
                    extent = next;
                }
                let scale = extent.0 as f32 / bounds.size.width;
                let retired = gpu.draw_scaled(scene, Some(damage), scale)?;
                if first_draw {
                    first_draw = false;
                    if smoke {
                        widgets::check_startup(&gpu.readback()?, extent.0, scale);
                    }
                    let _ = display.send_event(Action::FirstDraw);
                } else if gpu.last_draw_presented() {
                    if awaiting_presentation {
                        awaiting_presentation = false;
                        let _ = display.send_event(Action::Presented);
                    }
                    if smoke {
                        println!("Presented epoch {} at {extent:?}", scene.epoch);
                    }
                } else {
                    let _ = display.send_event(Action::Retry);
                }
                Ok(retired)
            },
        );
        if smoke {
            let proxy = self.proxy.clone();
            std::thread::spawn(move || {
                for action in [
                    Action::Replay,
                    Action::Minimum,
                    Action::Resize,
                    Action::Minimize,
                    Action::Restore,
                    Action::Finish,
                ] {
                    std::thread::sleep(core::time::Duration::from_millis(650));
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
            Action::FirstDraw => {
                // A hidden surface may not supply a drawable. Re-present the
                // retained image once the native window has been mapped.
                window.set_visible(true);
                window.request_redraw();
            }
            Action::Retry if !self.hidden => window.request_redraw(),
            Action::Retry => {}
            Action::Presented => self.presented = true,
            Action::Replay => {
                assert!(self.presented, "no startup frame presented before input");
                for (event, expected) in input::widget_trace(window.scale_factor()) {
                    self.route(&event);
                    assert_eq!(self.counter.count(), expected);
                }
            }
            Action::Minimum => {
                assert!(self.next_frame.is_none(), "animations did not settle");
                let min = self.limits.unwrap().min;
                println!("Requesting minimum client size {min:?}");
                let _ = window.request_inner_size(min);
            }
            Action::Resize => {
                let min = self.limits.unwrap().min;
                let actual = window.inner_size().to_logical::<f64>(window.scale_factor());
                assert!(actual.width >= min.width - 0.5 && actual.height >= min.height - 0.5);
                println!("Client size before expanding {actual:?}");
                let _ = window.request_inner_size(LogicalSize::new(720, 420));
            }
            Action::Minimize => window.set_minimized(true),
            Action::Restore => {
                window.set_minimized(false);
                window.request_redraw();
            }
            Action::Finish => {
                assert_eq!(self.counter.count(), 0);
                assert!(!self.hidden && !self.recover);
                assert_eq!(self.worker.as_ref().unwrap().queued(), 0);
                println!(
                    "Restored at {:?}, count {}, epoch {}",
                    window.inner_size(),
                    self.counter.count(),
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
                Event::Applied {
                    epoch,
                    result: Err(error),
                    ..
                } if self.snapshot_epoch == Some(epoch) => {
                    eprintln!("Recovery snapshot at epoch {epoch} rejected: {error:?}");
                    self.shutdown();
                    return;
                }
                Event::Applied { result: Err(_), .. } => self.recover = true,
                Event::Applied {
                    epoch,
                    result: Ok(()),
                    ..
                } => {
                    if self.snapshot_epoch == Some(epoch) {
                        self.snapshot_epoch = None;
                    }
                    self.commands.acknowledge(epoch);
                }
                _ => {}
            }
        }
        if self.recover && worker.queued() == 0 {
            self.submit(self.commands.snapshot(self.counter.extractor.scene()));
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
            WindowEvent::ScaleFactorChanged { .. } => {
                self.limits = None;
                self.send(true)
            }
            // Only the replay drives input while the smoke window has focus.
            _ if self.smoke => {}
            _ => {
                let scale = self.window.as_ref().unwrap().scale_factor();
                if let Some(event) = self.input.translate(&event, scale, self.start.elapsed()) {
                    self.route(&event);
                }
            }
        }
    }
}

/// Run the counter window.
#[derive(argh::FromArgs)]
struct Options {
    /// run the native smoke test
    #[argh(switch)]
    smoke: bool,
    /// save CPU reference frames
    #[argh(switch)]
    record: bool,
    /// replay animation
    #[argh(switch)]
    motion: bool,
    /// trace layout changes
    #[argh(switch)]
    layout: bool,
    /// run the widget CPU replay
    #[argh(switch)]
    cpu: bool,
    /// run offscreen GPU checks
    #[argh(switch)]
    offscreen: bool,
    /// reduce animation
    #[argh(switch)]
    reduced_motion: bool,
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
        options.record,
        options.motion,
        options.layout,
        options.cpu,
        options.offscreen,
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
        return syna::headless::run_script(widgets::WidgetCounter::default, &script, &output);
        #[cfg(not(feature = "headless"))]
        {
            let _ = (script, output);
            return Err("rebuild with --features headless".into());
        }
    }
    if options.output.is_some() {
        return Err("unexpected output directory without --headless".into());
    }
    if options.record {
        replay(false, true)?;
        return widgets::replay(false, true);
    }
    if options.motion {
        return widgets::animation::replay(false);
    }
    if options.layout {
        widgets::resize_trace();
        return Ok(());
    }
    if options.cpu {
        return widgets::replay(false, false);
    }
    if options.offscreen {
        damage::replay(Some(Gpu::offscreen(64, 48)?))?;
        replay(true, false)?;
        widgets::scaled_frames(true)?;
        widgets::animation::replay(true)?;
        return widgets::replay(true, false);
    }
    let events = EventLoop::with_user_event()
        .build()
        .map_err(|error| error.to_string())?;
    let mut app = App {
        proxy: events.create_proxy(),
        window: None,
        limits: None,
        worker: None,
        counter: WidgetCounter::live(options.reduced_motion),
        physical: Arc::new(AtomicU64::default()),
        input: HostInput::default(),
        start: Instant::now(),
        next_frame: None,

        recover: false,
        snapshot_epoch: None,
        commands: Default::default(),
        smoke: options.smoke,
        hidden: false,
        presented: false,
    };
    events.run_app(&mut app).map_err(|error| error.to_string())
}

#[test]
fn cpu_replay() {
    replay(false, false).unwrap()
}

#[test]
fn recorded_frames_survive_a_rejected_delta() {
    use {
        std::io::Cursor,
        syna::scene::{Error, Op},
    };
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

#[test]
fn recorded_input_at_both_scales() {
    for scale in [1., 2.] {
        let mut counter = Counter::interactive();
        let mut count = 0;
        counter.update(count, WIDTH, HEIGHT).unwrap();
        for (event, expected) in input::trace(scale) {
            let (activated, changed) = counter.input(&event);
            if activated {
                count += 1;
            }
            let delta = counter.update(count, WIDTH, HEIGHT);
            assert_eq!(delta.is_some(), activated || changed);
            assert_eq!(count, expected, "{event:?}");
        }
    }
}
