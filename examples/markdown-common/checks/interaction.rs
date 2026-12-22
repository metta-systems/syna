use {
    crate::{
        metal::{self, WARMUP},
        reader::Reader,
    },
    core::time::Duration,
    objc2_quartz_core::CACurrentMediaTime,
    std::{
        sync::{Arc, Mutex, mpsc},
        time::Instant,
    },
    syna::{
        Size,
        host::{Event, MemoryClipboard, Scroll, Viewport, Window},
        render::{Event as Feedback, Worker},
        wgpu::Gpu,
    },
    winit::{dpi::PhysicalSize, window::Window as Native},
};

pub fn run(
    mut gpu: Gpu,
    mut allocation: syna::wgpu::WindowAllocation,
    native: Arc<Native>,
    mode: &str,
    cycles: usize,
    wait_present: bool,
    stable: bool,
) -> Vec<(u64, f64)> {
    let fixed = mode.ends_with("-fixed");
    let mode = mode.trim_end_matches("-fixed");
    let long = mode == "paragraph";
    let source = if long {
        "word ".repeat(13108)
    } else {
        (0..100_000)
        .map(|index| {
            format!(
                "Paragraph {index}. A long line of text measures wrapping and the cost of resizing a document in its allocated grid cell.\n\n"
            )
        })
        .collect()
    };
    let mut reader = Reader::new(source);
    reader.reduced = true;
    let mut window = Window::new(reader, || {});
    let mut clipboard = MemoryClipboard::default();
    let (sender, receiver) = mpsc::channel();
    let current = native.inner_size();
    let mut startup_size = true;
    let clock = Instant::now();
    let requested = Arc::new(Mutex::new(current));
    let target = requested.clone();
    let mut worker = Worker::spawn_with_retirement(
        2,
        32 * 1024 * 1024,
        || {},
        move |scene, damage, _| {
            let start = Instant::now();
            let size = *target.lock().unwrap();
            let previous = allocation.extent();
            allocation.resize(size.into(), clock.elapsed());
            if startup_size {
                // Begin at the actual initial size, with no slack from setup.
                allocation.settle(Duration::MAX);
                startup_size = false;
            } else if previous != allocation.extent() {
                eprintln!(
                    "epoch {} backing {:?} -> {:?} for {size:?}",
                    scene.epoch,
                    previous,
                    allocation.extent()
                );
            }
            let settle = allocation.settle(clock.elapsed());
            let padded = settle.then(|| gpu.readback().unwrap());
            metal::mark_epoch(if settle { u64::MAX } else { scene.epoch });
            allocation.apply(&mut gpu);
            let configured = start.elapsed();
            let retired = gpu.draw(scene, Some(damage))?;
            if let Some(padded) = padded {
                let exact = gpu.readback().unwrap();
                let stride = size.width as usize * 4;
                assert_eq!(allocation.extent(), (size.width, size.height));
                assert_eq!(exact.len(), stride * size.height as usize);
                let difference = exact
                    .chunks_exact(stride)
                    .zip(padded.chunks_exact(previous.0 as usize * 4))
                    .flat_map(|(visible, backing)| visible.iter().zip(backing))
                    .map(|(visible, backing)| visible.abs_diff(*backing))
                    .max()
                    .unwrap();
                eprintln!(
                    "settled {previous:?} -> {:?}, max channel difference {difference}",
                    allocation.extent()
                );
                assert!(difference <= 1);
            }
            let _ = sender.send((configured, start.elapsed()));
            Ok(retired)
        },
    );
    let height = if long { 420 } else { 720 };
    let initial_width = match mode {
        "growth" | "wide" => 396,
        "paragraph" => 510,
        _ => 721,
    };
    let viewport = |width| {
        let size = PhysicalSize::new(if fixed { initial_width } else { width }, height);
        if !fixed || *requested.lock().unwrap() != size {
            let _ = native.request_inner_size(size);
            assert_eq!(native.inner_size(), size);
            // The benchmark knows the largest width in advance.
            *requested.lock().unwrap() = if stable {
                assert!(width <= initial_width);
                PhysicalSize::new(initial_width, height)
            } else {
                size
            };
        }
        Event::Viewport(Viewport {
            size: Size {
                width: width as f32,
                height: height as f32,
            },
            scale: 1.,
        })
    };
    let mut submit = |window: &mut Window<Reader>, worker: &mut Worker, event| {
        let start = Instant::now();
        window.event(event, worker.elapsed(), &mut clipboard);
        let frame = window.frame(worker.elapsed(), &mut clipboard);
        let journal = frame.transaction.expect("event must change the scene");
        let epoch = journal.epoch;
        worker.offer(journal).unwrap();
        let ui = start.elapsed();
        let (config, render) = receiver.recv_timeout(Duration::from_secs(10)).unwrap();
        while let Some(event) = worker.poll() {
            if let Feedback::Retired { through } = event {
                window.app.extractor.retire_through(through);
            }
        }
        (epoch, ui, config, render)
    };
    let scroll = |delta: f32| Event::Scroll(Scroll::Pixels([0., -delta]));
    submit(&mut window, &mut worker, viewport(initial_width));
    native.set_visible(true);
    let startup = Instant::now();
    while !metal::visible() {
        assert!(startup.elapsed() < Duration::from_secs(5));
        worker.request_redraw();
        receiver.recv_timeout(Duration::from_secs(2)).unwrap();
        while worker.poll().is_some() {}
        std::thread::sleep(Duration::from_millis(17));
    }
    submit(
        &mut window,
        &mut worker,
        scroll(if long { 680. } else { 2_000_000. }),
    );
    let first = window.app.view.list().key_at([0., 0.]).unwrap();
    if !long {
        let adjustment = window.app.view.list().row_top(first).unwrap() as f32;
        if adjustment.abs() > 0.01 {
            submit(&mut window, &mut worker, scroll(adjustment));
        }
    }
    let initial = window.app.view.offset();
    std::thread::sleep(Duration::from_millis(320));
    let mut inputs = Vec::new();
    let mut costs = [const { Vec::new() }; 4];
    let origin = Instant::now();
    for step in 0..WARMUP + cycles * 100 {
        let next = origin + Duration::from_secs_f64(step as f64 / 120.);
        if let Some(wait) = next.checked_duration_since(Instant::now()) {
            std::thread::sleep(wait);
        }
        let start = Instant::now();

        let stamp = CACurrentMediaTime();
        let phase = step % 10;
        let event = match mode {
            "scroll" => scroll(if step % 100 < 50 { 12. } else { -12. }),
            // Warm up below the initial width so every growth boundary is timed.
            "wide" => {
                let width = if step < WARMUP {
                    395 - step as u32
                } else {
                    let phase = ((step - WARMUP) % 100) as u32;
                    400 + 22 * phase.min(100 - phase)
                };
                viewport(width)
            }
            "paragraph" => viewport(510 - 38 * (phase + 1).min(9 - phase) as u32),
            _ => {
                let index = if step < WARMUP {
                    step
                } else {
                    WARMUP + (step - WARMUP) % 100
                };
                let width = if index < 55 {
                    720 - index as u32 * 6
                } else {
                    393 + (index - 55) as u32 * 6
                };
                viewport(if mode == "growth" {
                    1117 - width
                } else {
                    width
                })
            }
        };
        let request = start.elapsed();
        let (epoch, ui, config, render) = submit(&mut window, &mut worker, event);
        if wait_present {
            metal::wait_for_callback(epoch);
        }
        if matches!(mode, "rows" | "growth" | "wide") {
            assert_eq!(window.app.view.list().key_at([0., 0.]), Some(first));
        }
        if long && phase == 9 {
            assert!((window.app.view.offset() - initial).abs() < 1.);
        }
        inputs.push((epoch, stamp));
        if step >= WARMUP {
            for (values, duration) in costs.iter_mut().zip([request, ui, config, render]) {
                values.push(duration.as_secs_f64() * 1000.);
            }
        }
    }
    if !stable && !fixed && matches!(mode, "growth" | "wide" | "rows") {
        std::thread::sleep(Duration::from_millis(320));
        worker.request_redraw();
        receiver.recv_timeout(Duration::from_secs(10)).unwrap();
        metal::wait_for_callback(u64::MAX);
    }
    for (name, values) in [
        "native request",
        "UI",
        "configure",
        "render including configure",
    ]
    .into_iter()
    .zip(costs)
    {
        metal::report(name, values);
    }
    inputs
}
