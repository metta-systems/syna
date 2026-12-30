//! Deterministic host replay. See doc/agentic/plan/14-frame-measurements.md.
#[path = "../../../common/heap.rs"]
mod heap;
mod painted;

use {
    core::{hint::black_box, time::Duration},
    std::time::Instant,
    syna::{
        extract::Extractor,
        input::{Dispatcher, Interactive},
        prelude::*,
        render::cpu_frame,
        scene::Scene,
        text::Text,
    },
};

fn report<const N: usize>(case: &str, count: usize, names: [&str; N], rows: &mut [[usize; N]]) {
    for (index, name) in names.iter().enumerate() {
        rows.sort_unstable_by_key(|row| row[index]);
        let at = |rank: usize| rows[(rows.len() * rank).div_ceil(100) - 1][index];
        println!(
            "{case},{count},{},{name},{},{},{}",
            rows.len(),
            at(50),
            at(95),
            at(99)
        );
    }
}

struct Trace {
    world: World,
    layout: Layout,
    dispatcher: Dispatcher,
    extractor: Extractor,
    scene: Scene,
    bounds: Rect,
    target: Entity,
    parents: [Entity; 2],
    branch: Entity,
    value: Signal<u32>,
}

impl Trace {
    fn new(count: usize) -> Self {
        let mut world = World::new();
        let mut layout = Layout::default();
        layout.set_text(
            Text::new([epaint_default_fonts::HACK_REGULAR.into()], 1024 * 1024).unwrap(),
            1.,
        );
        let target = world.spawn();
        world.insert(target, Interactive::default()).unwrap();
        world
            .set(
                target,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color: 0x101010ff,
                },
            )
            .unwrap();
        let parents = core::array::from_fn(|_| world.spawn());
        world
            .set(parents[1], PaintStyle::TRANSLATION, [20., 0.])
            .unwrap();
        let branch = world.spawn();
        let label = world.spawn();
        world.attach(parents[0], branch).unwrap();
        world.attach(branch, label).unwrap();
        world.insert(label, Label::new("")).unwrap();
        let value = world.signal(0u32);
        world
            .bind(label, Label::TEXT, move |context| {
                Ok(format!("Row {}", context.read(value)?))
            })
            .unwrap();
        for _ in 5..count {
            let entity = world.spawn();
            world.insert(entity, Interactive::default()).unwrap();
            world
                .set(entity, PaintStyle::TRANSLATION, [50., 0.])
                .unwrap();
        }
        let bounds = Rect {
            size: Size {
                width: 160.,
                height: 64.,
            },
            ..Default::default()
        };
        Self {
            world,
            layout,
            dispatcher: Dispatcher::default(),
            extractor: Extractor::default(),
            scene: Scene::default(),
            bounds,
            target,
            parents,
            branch,
            value,
        }
    }

    fn edit(&mut self, case: &str, step: u32) -> usize {
        let alternate = step % 2;
        let mut visits = 0;
        match case {
            "paint" | "burst" => {
                if case == "burst" {
                    for index in 0..32 {
                        visits += self
                            .dispatcher
                            .dispatch(
                                &mut self.world,
                                &InputEvent {
                                    at: Duration::from_micros(u64::from(step) * 1000 + index),
                                    modifiers: Default::default(),
                                    input: Input::Pointer {
                                        kind: Default::default(),
                                        id: 0,
                                        position: [10., 10.],
                                        change: PointerChange::Move,
                                    },
                                },
                                |_, _, _| {},
                            )
                            .visits;
                    }
                }
                self.world
                    .set(
                        self.target,
                        PaintStyle::BACKGROUND,
                        Background {
                            bounds: None,
                            color: 0x101010ff + (alternate << 28),
                        },
                    )
                    .unwrap();
            }
            "label" => {
                self.world.set_signal(self.value, alternate).unwrap();
            }
            "theme" => {
                self.world
                    .set_theme(TextStyle::COLOR, Some(0xff | (alternate << 24)))
                    .unwrap();
            }
            "move" => {
                self.world
                    .attach(self.parents[alternate as usize], self.branch)
                    .unwrap();
            }
            "resize" => self.bounds.size.width = 160. + 16. * alternate as f32,
            "idle" => (),
            _ => unreachable!(),
        }
        visits
    }

    fn frame(&mut self, case: &str, step: u32) -> [usize; 17] {
        heap::reset();
        let start = Instant::now();
        let hit_visits = self.edit(case, step);
        let edited = Instant::now();
        self.world.commit().unwrap();
        let bound = Instant::now();
        let stats = self
            .layout
            .update(&mut self.world, self.bounds, Duration::ZERO)
            .unwrap();
        let laid_out = Instant::now();
        let journal = self
            .extractor
            .extract(&self.world, &self.layout, &stats)
            .unwrap();
        let extracted = Instant::now();
        self.dispatcher.commit(&self.world, &self.layout);
        let committed = Instant::now();
        if let Some(transaction) = &journal {
            self.scene.apply(transaction).unwrap();
        }
        let applied = Instant::now();
        if journal.is_some() {
            black_box(cpu_frame(&self.scene, self.bounds.size.width as u16, 64));
        }
        let rendered = Instant::now();
        let (allocations, peak) = heap::counters();
        assert_eq!(&self.scene, self.extractor.scene());
        if case == "idle" {
            assert!(stats.next_deadline.is_none());
        }
        let nanos = |duration: Duration| duration.as_nanos() as usize;
        [
            nanos(edited - start),
            nanos(bound - edited),
            nanos(laid_out - bound),
            nanos(extracted - laid_out),
            nanos(committed - extracted),
            nanos(applied - committed),
            nanos(rendered - applied),
            nanos(committed - start),
            nanos(rendered - start),
            hit_visits,
            stats.passes.iter().sum(),
            self.extractor.visited(),
            journal.as_ref().map_or(0, |journal| journal.bytes()),
            allocations,
            peak,
            usize::from(stats.next_deadline.is_some()),
            self.dispatcher.commit_visits(),
        ]
    }
}

fn replay(count: usize, samples: u32) {
    for case in ["paint", "label", "theme", "move", "idle", "burst", "resize"] {
        let mut trace = Trace::new(count);
        trace.frame("idle", 0);
        let mut rows = Vec::with_capacity(samples as usize);
        for step in 1..=samples {
            let previous = trace.scene.epoch;
            rows.push(trace.frame(case, step));
            if case == "idle" {
                assert_eq!(trace.scene.epoch, previous);
            } else {
                assert!(trace.scene.epoch > previous, "{case} step {step}");
            }
            // Both alternating states have an independently constructed oracle.
            if step <= 2 {
                let mut fresh = Trace::new(count);
                fresh.frame(case, step);
                assert!(
                    fresh.scene.items() == trace.scene.items(),
                    "{case} step {step}"
                );
                assert!(fresh.scene.fonts().eq(trace.scene.fonts()));
            }
        }
        let missed = rows
            .iter()
            .filter(|row| row[8] as u128 * 120 > 1_000_000_000)
            .count();
        eprintln!("{case} {count} total over 8.33ms: {missed}/{samples}");
        report(
            case,
            count,
            [
                "edit_ns",
                "bindings_ns",
                "layout_ns",
                "extract_ns",
                "geometry_ns",
                "apply_ns",
                "cpu_ns",
                "commit_ns",
                "total_ns",
                "hit_visits",
                "pass_visits",
                "extract_visits",
                "bytes",
                "allocations",
                "peak_heap_bytes",
                "deadlines",
                "geometry_visits",
            ],
            &mut rows,
        );
    }
}

fn main() {
    println!("case,entities,samples,metric,p50,p95,p99");
    let samples = std::env::var("SYNA_SAMPLES").map_or(101, |value| value.parse().unwrap());
    assert!(samples >= 2);
    match std::env::var("SYNA_TRACE").as_deref() {
        Ok("buttons") => {
            for count in [1_000, 10_000, 100_000] {
                unrelated_buttons(count, samples);
            }
        }
        Ok("bindings") => {
            for count in [1_000, 10_000, 100_000] {
                clipped_bindings(count, samples);
            }
        }
        Ok("painted") => painted::run(samples, false),
        Ok("painted-gpu") => painted::run(samples, true),
        Ok("gpu") => widgets(samples, true),
        Ok("worker") => {
            widgets(samples, false);
            stall(samples);
        }
        _ => {
            for count in [1000, 10000, 100000] {
                replay(count, samples);
            }
        }
    }
}

fn widgets(samples: u32, gpu: bool) {
    let mut ui = Ui::default();
    ui.reduced_motion = true;
    ui.layout.set_text(
        Text::new([epaint_default_fonts::HACK_REGULAR.into()], 1024 * 1024).unwrap(),
        1.,
    );
    let column = ui.column();
    let label = column.label(&mut ui, "");
    column.button(&mut ui, "Increment");
    let value = ui.world.signal(0u32);
    ui.world
        .bind(label.0, Label::TEXT, move |context| {
            Ok(format!("Count: {}", context.read(value)?))
        })
        .unwrap();
    let bounds = Rect {
        size: Size {
            width: 320.,
            height: 180.,
        },
        ..Default::default()
    };
    let mut extractor = Extractor::default();
    let mut scene = Scene::default();
    let mut renderer = gpu.then(|| syna::wgpu::Gpu::offscreen(320, 180).expect("GPU unavailable"));
    let mut rows = Vec::with_capacity(samples as usize);
    for step in 0..=samples {
        heap::reset();
        let start = Instant::now();
        ui.world.set_signal(value, step % 2).unwrap();
        ui.world.commit().unwrap();
        let bound = Instant::now();
        let stats = ui.update(bounds, Duration::ZERO).unwrap();
        let updated = Instant::now();
        let journal = extractor
            .extract(&ui.world, &ui.layout, &stats)
            .unwrap()
            .unwrap();
        let extracted = Instant::now();
        let damage = scene.apply(&journal).unwrap();
        let applied = Instant::now();
        if let Some(renderer) = &mut renderer {
            renderer.draw(&scene, Some(&damage)).unwrap();
        } else {
            black_box(cpu_frame(&scene, 320, 180));
        }
        let rendered = Instant::now();
        let (allocations, peak) = heap::counters();
        assert_eq!(&scene, extractor.scene());
        if step != 0 {
            let nanos = |duration: Duration| duration.as_nanos() as usize;
            rows.push([
                nanos(bound - start),
                nanos(updated - bound),
                nanos(extracted - updated),
                nanos(applied - extracted),
                nanos(rendered - applied),
                nanos(rendered - start),
                allocations,
                peak,
            ]);
        }
    }
    if let Some(renderer) = &mut renderer {
        let incremental = renderer.readback().unwrap();
        renderer.draw(&scene, None).unwrap();
        assert_eq!(incremental, renderer.readback().unwrap());
    }
    report(
        if gpu { "gpu" } else { "cpu" },
        ui.world.traversal().preorder().len(),
        [
            "signal_bindings_ns",
            "ui_update_ns",
            "extract_ns",
            "apply_ns",
            "draw_ns",
            "total_ns",
            "allocations",
            "peak_heap_bytes",
        ],
        &mut rows,
    );
}

fn stall(samples: u32) {
    use {
        std::sync::mpsc,
        syna::{
            render::{Event, OfferError, Worker},
            scene::Op,
        },
    };
    let mut trace = Trace::new(1000);
    trace.frame("idle", 0);
    let id = trace
        .extractor
        .id(trace.target, syna::extract::VisualRole::Background)
        .unwrap();
    let mut rows = Vec::new();
    let timeout = Duration::from_secs(5);
    for _ in 0..samples {
        let (resume, gate) = mpsc::channel();
        let (wake, events) = mpsc::channel();
        let (sent, received) = mpsc::channel();
        let mut worker = Worker::spawn(
            2,
            2 * 1024 * 1024,
            move || wake.send(()).unwrap(),
            move |scene, _, _| {
                if scene.epoch == 1 {
                    gate.recv_timeout(timeout).unwrap();
                } else {
                    sent.send(scene.clone()).unwrap();
                }
                Ok(())
            },
        );
        let mut expected = trace.scene.clone();
        worker.offer(expected.snapshot()).unwrap();
        events.recv_timeout(timeout).unwrap();
        assert!(matches!(
            worker.poll(),
            Some(Event::Applied { result: Ok(()), .. })
        ));
        heap::reset();
        let start = Instant::now();
        for epoch in 2..=33 {
            let mut visual = expected.visual(id).unwrap().clone();
            visual.color = epoch as u32 * 256 + 255;
            let journal = syna::scene::Transaction {
                base: Some(epoch - 1),
                epoch,
                ops: vec![Op::Set(id, visual)],
            };
            expected.apply(&journal).unwrap();
            worker.offer(journal).unwrap();
        }
        assert!(matches!(
            worker.offer(expected.snapshot()),
            Err(OfferError::Busy(_))
        ));
        let stalled = Instant::now();
        let depth = worker.queued();
        let bytes = worker.bytes() + worker.pending_bytes();
        let mut wakeups = 0;
        resume.send(()).unwrap();
        while worker.queued() > 0 {
            events.recv_timeout(timeout).unwrap();
            wakeups += 1;
            assert!(matches!(
                worker.poll(),
                Some(Event::Applied { result: Ok(()), .. })
            ));
        }
        let mut last = received.recv_timeout(timeout).unwrap();
        while last.epoch < expected.epoch {
            last = received.recv_timeout(timeout).unwrap();
        }
        let drained = Instant::now();
        assert_eq!(last, expected);
        let (allocations, peak) = heap::counters();
        rows.push([
            (stalled - start).as_nanos() as usize,
            (drained - stalled).as_nanos() as usize,
            depth,
            bytes,
            wakeups,
            allocations,
            peak,
        ]);
    }
    report(
        "stall",
        1000,
        [
            "burst_ns",
            "drain_ns",
            "queue_depth",
            "queued_pending_bytes",
            "wakeups",
            "allocations",
            "peak_heap_bytes",
        ],
        &mut rows,
    );
}

/// Keep every consumer mounted so clipping is the only visibility difference.
fn clipped_bindings(count: usize, samples: u32) {
    let mut world = World::new();
    let mut layout = Layout::default();
    let viewport = world.spawn();
    let bounds = Rect {
        size: Size {
            width: 320.,
            height: 400.,
        },
        ..Default::default()
    };
    layout.fixed_rows(viewport, bounds.size, 20., 0.);
    let signal = world.signal(0u32);
    for _ in 0..count {
        let row = world.spawn();
        world.attach(viewport, row).unwrap();
        world
            .bind(row, TextStyle::COLOR, move |context| context.read(signal))
            .unwrap();
    }
    layout.update(&mut world, bounds, Duration::ZERO).unwrap();
    let visible = world
        .children(viewport)
        .filter(|&entity| {
            let (bounds, clip) = layout.geometry(entity).unwrap();
            bounds.intersect(clip).is_some()
        })
        .count();
    assert_eq!(visible, 20);
    let mut rows = Vec::with_capacity(samples as usize);
    for step in 1..=samples {
        world.set_signal(signal, step).unwrap();
        let start = Instant::now();
        world.commit().unwrap();
        let elapsed = start.elapsed();
        let stats = world.binding_stats();
        assert_eq!(world.drain_property_changes().count(), stats.evaluations);
        rows.push([visible, stats.evaluations, elapsed.as_nanos() as usize]);
    }
    report(
        "bindings",
        count,
        ["visible", "evaluations", "commit_ns"],
        &mut rows,
    );
}

/// Change only one container's fill. Every button should keep its style.
fn unrelated_buttons(count: usize, samples: u32) {
    let mut ui = Ui::default();
    ui.reduced_motion = true;
    let bounds = Rect {
        size: Size {
            width: 320.,
            height: 180.,
        },
        ..Default::default()
    };
    let mut target = None;
    for _ in 0..count / 4 {
        let column = ui.column();
        column.button(&mut ui, "Press");
        target.get_or_insert(column.0);
    }
    let target = target.unwrap();
    let mut rows = Vec::with_capacity(samples as usize);
    for step in 0..=samples {
        ui.world
            .set(
                target,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color: 0xff + ((step % 2) << 8),
                },
            )
            .unwrap();
        heap::reset();
        let start = Instant::now();
        let stats = ui.update(bounds, Duration::ZERO).unwrap();
        let elapsed = start.elapsed();
        let (allocations, _) = heap::counters();
        if step == 0 {
            assert_eq!(ui.world.traversal().preorder().len(), count);
            continue;
        }
        assert_eq!(stats.changed, [target]);
        assert_eq!(
            (stats.measured, stats.arranged, stats.next_deadline),
            (0, 0, None)
        );
        assert_eq!(ui.input().commit_visits(), 0);
        assert_eq!(ui.widget_visits(), 0);
        rows.push([
            elapsed.as_nanos() as usize,
            allocations,
            ui.input().commit_visits(),
            ui.widget_visits(),
        ]);
    }
    report(
        "buttons",
        count,
        [
            "ui_update_ns",
            "allocations",
            "geometry_visits",
            "widget_visits",
        ],
        &mut rows,
    );
}
