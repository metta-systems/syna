//! Metal presentation timing for a single 1000×760 replay at 120 Hz.
use {
    block2::RcBlock,
    core::{
        ptr::NonNull,
        sync::atomic::{AtomicU64, Ordering},
        time::Duration,
    },
    objc2::{
        ClassType, define_class, msg_send,
        rc::Retained,
        runtime::{AnyObject, ProtocolObject},
    },
    objc2_metal::MTLDrawable,
    objc2_quartz_core::{CAMetalDrawable, CAMetalLayer},
    std::{
        sync::{Arc, Mutex, OnceLock},
        time::Instant,
    },
    winit::{
        application::ApplicationHandler,
        dpi::{PhysicalPosition, PhysicalSize},
        event::WindowEvent,
        event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
        raw_window_handle::{HasWindowHandle, RawWindowHandle},
        window::{Window, WindowId},
    },
};

pub const WARMUP: usize = 10;

type Interaction = fn(
    syna::wgpu::Gpu,
    syna::wgpu::WindowAllocation,
    Arc<Window>,
    &str,
    usize,
    bool,
    bool,
) -> Vec<(u64, f64)>;

pub fn mark_epoch(epoch: u64) {
    EPOCH.store(epoch, Ordering::Relaxed);
}

pub fn visible() -> bool {
    FIRST_PRESENT.get().is_some()
}

type Replay = fn(syna::wgpu::Gpu, fn(u64), fn() -> bool, Box<dyn FnOnce()>);
// One process per launch. Keep the CPU callback clock separate from presentedTime.
static START: OnceLock<Instant> = OnceLock::new();
static FIRST_PRESENT: OnceLock<Instant> = OnceLock::new();

fn startup_event(label: &str) {
    if let Some(start) = START.get() {
        eprintln!("startup,{label},{}", start.elapsed().as_nanos());
    }
}

static ACQUIRED: AtomicU64 = AtomicU64::new(0);
static EPOCH: AtomicU64 = AtomicU64::new(0);
static FRAME_READY: std::sync::Condvar = std::sync::Condvar::new();

pub fn wait_for_callback(epoch: u64) {
    let (_guard, timeout) = FRAME_READY
        .wait_timeout_while(TIMES.lock().unwrap(), Duration::from_secs(2), |times| {
            !times.iter().rev().any(|&(id, _)| id == epoch)
        })
        .unwrap();
    assert!(!timeout.timed_out(), "missing callback for {epoch}");
}

static TIMES: Mutex<Vec<(u64, f64)>> = Mutex::new(Vec::new());

define_class!(
    // SAFETY: Stateless subclass with the same threading and ownership rules as CAMetalLayer.
    #[unsafe(super(CAMetalLayer))]
    struct TimingLayer;

    impl TimingLayer {
        #[unsafe(method_id(nextDrawable))]
        fn next_drawable(&self) -> Option<Retained<ProtocolObject<dyn CAMetalDrawable>>> {
            // SAFETY: Call the superclass implementation with its original signature.
            let drawable: Option<Retained<ProtocolObject<dyn CAMetalDrawable>>> = unsafe {
                msg_send![super(self), nextDrawable]
            };
            drawable.inspect(|drawable| {
                ACQUIRED.fetch_add(1, Ordering::Relaxed);
                let epoch = EPOCH.load(Ordering::Relaxed);
                let handler = RcBlock::new(move |frame: NonNull<ProtocolObject<dyn MTLDrawable>>| {
                    // SAFETY: Metal keeps the drawable alive for the callback.
                    let time = unsafe { frame.as_ref() }.presentedTime();
                    if time > 0. {
                        FIRST_PRESENT.get_or_init(|| {
                            startup_event("presented_callback");
                            Instant::now()
                        });
                    }
                    TIMES.lock().unwrap().push((epoch, time));
                    FRAME_READY.notify_all();
                });
                // SAFETY: Metal copies the valid block and the closure owns its data.
                unsafe { drawable.addPresentedHandler(RcBlock::as_ptr(&handler)) };
            })
        }
    }
);

/// Measure Metal presentation during six Markdown animation stalls.
#[derive(argh::FromArgs, Debug)]
struct Options {
    /// resize the native window within the initial drawable bounds
    #[argh(switch)]
    stable_surface: bool,
    /// wait for the previous drawable callback before the next event
    #[argh(switch)]
    wait_present: bool,
    /// native trace (rows, growth, wide, paragraph, scroll, rows-fixed, paragraph-fixed)
    #[argh(option)]
    workload: Option<String>,
    /// number of measured 100-step cycles
    #[argh(option, default = "1")]
    cycles: usize,
    /// show before renderer setup (original probe)
    #[argh(switch)]
    early_show: bool,
    /// disable AppKit opening effects on this window
    #[argh(switch)]
    no_open_animation: bool,
    /// use macOS accessory activation without a Dock icon
    #[argh(switch)]
    accessory: bool,
    /// let the event loop run for 320 ms before creating the window
    #[argh(switch)]
    settle_app: bool,
}

impl Options {
    fn validate(&self) -> Result<(), &'static str> {
        if self.stable_surface && !matches!(self.workload.as_deref(), Some("rows" | "paragraph")) {
            return Err("--stable-surface requires --workload rows or paragraph");
        }
        if self.wait_present && self.workload.is_none() {
            return Err("--wait-present requires --workload");
        }
        if self.workload.as_deref().is_some_and(|mode| {
            !matches!(
                mode,
                "rows"
                    | "growth"
                    | "wide"
                    | "paragraph"
                    | "scroll"
                    | "rows-fixed"
                    | "paragraph-fixed"
            )
        }) {
            return Err(
                "choose rows, growth, wide, paragraph, scroll, rows-fixed or paragraph-fixed",
            );
        }
        if !(1..=100).contains(&self.cycles) || (self.workload.is_none() && self.cycles != 1) {
            return Err("choose 1 to 100 cycles for an interaction workload");
        }
        if self.early_show && (self.no_open_animation || self.workload.is_some()) {
            return Err("omit --early-show for interaction or opening-effect checks");
        }
        Ok(())
    }
}

#[test]
fn startup_variants_require_a_hidden_window_to_change_appkit_effects() {
    use argh::FromArgs;
    let parse = |args: &[&str]| Options::from_args(&["display-stall"], args).unwrap();
    assert!(!parse(&[]).early_show);
    assert!(
        parse(&["--stable-surface", "--workload", "rows-fixed"])
            .validate()
            .is_err()
    );
    assert!(
        parse(&["--stable-surface", "--workload", "paragraph"])
            .validate()
            .is_ok()
    );
    assert!(parse(&["--wait-present"]).validate().is_err());
    assert!(
        parse(&["--workload", "paragraph-fixed", "--cycles", "0"])
            .validate()
            .is_err()
    );
    assert!(
        parse(&["--workload", "rows", "--wait-present"])
            .validate()
            .is_ok()
    );
    assert!(
        parse(&["--early-show", "--no-open-animation"])
            .validate()
            .is_err()
    );
    assert!(
        parse(&["--accessory", "--settle-app", "--no-open-animation"])
            .validate()
            .is_ok()
    );
}

struct Probe {
    options: Options,
    open_at: Option<Instant>,
    window: Option<Arc<Window>>,
    replay: Replay,
    interaction: Interaction,
    worker: Option<std::thread::JoinHandle<Vec<(u64, f64)>>>,
}

impl Probe {
    fn open(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let Some(monitor) = events
            .available_monitors()
            .find(|monitor| matches!(monitor.refresh_rate_millihertz(), Some(119_000..=121_000)))
        else {
            events.exit();
            return;
        };
        let origin = monitor.position();
        let size = monitor.size();
        let position = PhysicalPosition::new(
            origin.x + (size.width as i32 - 1000) / 2,
            origin.y + (size.height as i32 - 760) / 2,
        );
        let early = self.options.early_show;
        startup_event("create");
        let window = Arc::new(
            events
                .create_window(
                    Window::default_attributes()
                        .with_visible(early)
                        .with_title("Syna · Metal pacing")
                        .with_inner_size(
                            PhysicalSize::new(1000, 760).to_logical::<f64>(monitor.scale_factor()),
                        )
                        .with_resizable(false),
                )
                .unwrap(),
        );
        startup_event("created");
        window.set_outer_position(position.to_logical::<f64>(monitor.scale_factor()));
        let RawWindowHandle::AppKit(handle) = window.window_handle().unwrap().as_raw() else {
            unreachable!()
        };
        // SAFETY: This is the live winit NSView on the main thread. Install
        // the backing layer before wgpu obtains it from raw-window-metal.
        unsafe {
            let view = handle.ns_view.cast::<AnyObject>().as_ref();
            if self.options.no_open_animation {
                let native: Retained<AnyObject> = msg_send![view, window];
                // NSWindowAnimationBehavior uses NSInteger on macOS.
                const NO_ANIMATION: isize = 2;
                let _: () = msg_send![&*native, setAnimationBehavior: NO_ANIMATION];
            }
            let layer: Retained<TimingLayer> = msg_send![TimingLayer::class(), new];
            let _: () = msg_send![view, setLayer: &*layer];
            let _: () = msg_send![view, setWantsLayer: true];
        }
        if window.current_monitor().as_ref() != Some(&monitor)
            || window.inner_size() != PhysicalSize::new(1000, 760)
        {
            eprintln!(
                "Wrong display or size {:?} {:?}",
                window.current_monitor(),
                window.inner_size()
            );
            events.exit();
            return;
        }
        println!(
            "{:?} {:?} {:?} mHz",
            monitor.name(),
            monitor.size(),
            monitor.refresh_rate_millihertz()
        );
        let gpu = syna::wgpu::Gpu::window(window.clone(), 1000, 760).unwrap();
        startup_event("gpu_ready");
        self.window = Some(window.clone());
        let replay = self.replay;
        let interaction = self.interaction;
        let workload = self.options.workload.clone();
        let cycles = self.options.cycles;
        let wait_present = self.options.wait_present;
        let stable = self.options.stable_surface;
        let allocation = gpu.window_allocation();
        self.worker = Some(std::thread::spawn(move || {
            let inputs = if let Some(mode) = workload {
                interaction(gpu, allocation, window, &mode, cycles, wait_present, stable)
            } else {
                replay(
                    gpu,
                    mark_epoch,
                    visible,
                    Box::new(move || {
                        if !early {
                            startup_event("show");
                            window.set_visible(true)
                        }
                    }),
                );
                Vec::new()
            };
            std::thread::sleep(Duration::from_millis(150));
            inputs
        }));
    }
}

impl ApplicationHandler<()> for Probe {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.options.settle_app {
            self.open_at = Some(Instant::now() + Duration::from_millis(320));
        } else {
            self.open(events);
        }
    }

    fn window_event(&mut self, events: &ActiveEventLoop, _: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => events.exit(),
            WindowEvent::Occluded(false) => startup_event("unoccluded"),
            WindowEvent::Focused(true) => startup_event("focused"),
            _ => {}
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        if let Some(deadline) = self.open_at {
            if Instant::now() < deadline {
                events.set_control_flow(ControlFlow::WaitUntil(deadline));
                return;
            }
            self.open_at = None;
            self.open(events);
        }
        if self
            .worker
            .as_ref()
            .is_some_and(|worker| worker.is_finished())
        {
            events.exit();
        } else {
            events.set_control_flow(ControlFlow::wait_duration(Duration::from_millis(100)));
        }
    }
}

fn intervals(samples: &[(u64, f64)]) -> (Vec<f64>, usize) {
    let mut displayed: Vec<_> = samples
        .iter()
        .copied()
        .filter(|&(_, time)| time > 0.)
        .collect();
    displayed.sort_unstable_by(|left, right| left.1.total_cmp(&right.1));
    let mut gaps = Vec::new();
    let mut missed = 0;
    for pair in displayed.windows(2) {
        // Exclude the intentional pause between animations.
        if pair[0].0 == pair[1].0 {
            let seconds = pair[1].1 - pair[0].1;
            missed += ((seconds * 120.).round() as usize).saturating_sub(1);
            gaps.push(seconds * 1000.);
        }
    }
    gaps.sort_unstable_by(f64::total_cmp);
    (gaps, missed)
}

// Startup can include repeated exposes. A positive callback for the initial
// epoch is required before the producer offers the first motion.
fn animation_samples(samples: &[(u64, f64)]) -> Vec<(u64, f64)> {
    let startup = samples
        .iter()
        .map(|pair| pair.0)
        .min()
        .expect("no drawable callbacks");
    samples
        .iter()
        .copied()
        .filter(|&(epoch, _)| epoch != startup)
        .collect()
}

#[test]
fn startup_exposes_do_not_count_as_animation_misses() {
    let animation = animation_samples(&[(5, 0.), (5, 1.), (6, 1.3), (5, 1.2), (6, 1.30833)]);
    assert_eq!(animation, [(6, 1.3), (6, 1.30833)]);
    assert_eq!(intervals(&animation).1, 0);
}

#[test]
fn counts_refreshes_within_each_motion_even_if_callbacks_arrive_out_of_order() {
    let (gaps, missed) = intervals(&[(1, 0.), (2, 1.025), (2, 1.), (3, 2.), (3, 2.00833)]);
    assert_eq!(gaps.len(), 2);
    assert_eq!(missed, 2);
}

pub fn run(replay: Replay, interaction: Interaction) -> Result<(), &'static str> {
    use winit::platform::macos::{ActivationPolicy, EventLoopBuilderExtMacOS};
    let options: Options = argh::from_env();
    options.validate()?;
    if std::env::var_os("SYNA_TRACE_PRESENT").is_some() {
        START.set(Instant::now()).unwrap();
    }
    println!("mode {options:?}");
    let mut builder = EventLoop::builder();
    if options.accessory {
        builder.with_activation_policy(ActivationPolicy::Accessory);
    }
    let events = builder.build().unwrap();
    let mut probe = Probe {
        options,
        open_at: None,
        window: None,
        worker: None,
        replay,
        interaction,
    };
    events.run_app(&mut probe).unwrap();
    let inputs = probe
        .worker
        .ok_or("enable a 120 Hz display with room for a 1000x760 window")?
        .join()
        .unwrap();
    let samples = TIMES.lock().unwrap();
    assert_eq!(
        samples.len() as u64,
        ACQUIRED.load(Ordering::Relaxed),
        "missing Metal callbacks"
    );
    if !inputs.is_empty() {
        let (warmup, measured) = inputs.split_at(WARMUP);
        let (presented, _, _) = interaction_timings(warmup, &samples);
        println!("warmup {}/{} presented", presented.len(), warmup.len());
        report_interactions(measured, &samples);
    } else {
        let animation = animation_samples(&samples);
        let first = animation
            .iter()
            .map(|pair| pair.0)
            .min()
            .expect("no animation frames");
        let (initial, later): (Vec<_>, Vec<_>) = animation
            .iter()
            .copied()
            .partition(|&(epoch, _)| epoch == first);
        for (label, frames) in [("first motion", initial), ("later motions", later)] {
            let (gaps, misses) = intervals(&frames);
            println!(
                "{label}: {} intervals, {misses} missed refreshes",
                gaps.len()
            );
        }
        let (gaps, missed) = intervals(&animation);
        let count = gaps.len();
        assert!(count > 0, "no displayed animation intervals");
        let skipped = animation.iter().filter(|(_, time)| *time == 0.).count();
        println!(
            "{count} display intervals, p50 {:.3} ms p95 {:.3} ms p99 {:.3} ms, {missed} missed refreshes, {skipped}/{} zero timestamps",
            gaps[count / 2],
            gaps[count * 95 / 100],
            gaps[count * 99 / 100],
            animation.len()
        );
    }
    if std::env::var_os("SYNA_TRACE_PRESENT").is_some() {
        for (epoch, time) in samples.iter() {
            println!("display,{epoch},{time:.9}");
        }
    }
    Ok(())
}

pub fn report(label: &str, mut values: Vec<f64>) {
    values.sort_unstable_by(f64::total_cmp);
    let count = values.len();
    if count == 0 {
        println!("{label} unavailable");
        return;
    }
    let percentile = |percent: usize| values[(count * percent).div_ceil(100) - 1];
    println!(
        "{label} n={count} p50 {:.3} p95 {:.3} p99 {:.3} ms",
        percentile(50),
        percentile(95),
        percentile(99)
    );
}

fn interaction_timings(
    inputs: &[(u64, f64)],
    samples: &[(u64, f64)],
) -> (Vec<f64>, Vec<f64>, usize) {
    let displayed: std::collections::BTreeMap<_, _> = samples
        .iter()
        .copied()
        .filter(|&(_, time)| time > 0.)
        .collect();
    let mut latency = Vec::new();
    let mut gaps = Vec::new();
    let mut missed = 0;
    let mut previous = None;
    for &(epoch, start) in inputs {
        if let Some(&time) = displayed.get(&epoch) {
            assert!(time >= start, "inconsistent Metal and input timestamps");
            latency.push((time - start) * 1000.);
            if let Some(last) = previous {
                let seconds: f64 = time - last;
                assert!(seconds > 0.);
                gaps.push(seconds * 1000.);
                missed += ((seconds * 120.).round() as usize).saturating_sub(1);
            }
            previous = Some(time);
        } else if inputs.len() <= 500 {
            eprintln!("unpresented epoch {epoch}");
        }
    }
    (latency, gaps, missed)
}

#[test]
fn matches_epochs_without_inventing_timestamps_for_dropped_resizes() {
    let events = [(2, 1.0), (3, 1.01), (4, 1.02)];
    let (latency, gaps, missed) =
        interaction_timings(&events, &[(4, 1.035), (1, 0.9), (3, 0.), (2, 1.01)]);
    assert_eq!(latency.len(), 2);
    assert!((latency[1] - 15.).abs() < 0.001);
    assert_eq!(gaps.len(), 1);
    assert_eq!(missed, 2);
    assert!(interaction_timings(&events, &[(4, 1.035)]).1.is_empty());
}

fn report_interactions(inputs: &[(u64, f64)], samples: &[(u64, f64)]) {
    let (latency, gaps, missed) = interaction_timings(inputs, samples);
    let missing = inputs.len() - latency.len();
    println!("{} events, {missing} without presentation", inputs.len());
    if !gaps.is_empty() {
        println!("{missed} missed refreshes between displayed frames");
    }
    report("event to Metal presentation", latency);
    report("display intervals", gaps);
}
