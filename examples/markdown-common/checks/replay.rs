use crate::{SAMPLE, reader::Reader};
use std::time::Instant;
use syna::{Size, render::cpu_frame_scaled, scene::Scene, wgpu::Gpu};

pub fn run(use_gpu: bool, record: bool) {
    // Measure through the first UI transaction before warming the font cache.
    let start = Instant::now();
    let mut first = Reader::new(SAMPLE.into());
    first.resize(Size {
        width: 800.,
        height: 440.,
    });
    first.frame().unwrap();
    println!(
        "Reader creation through first UI transaction {:?}",
        start.elapsed()
    );
    drop(first);

    for (width, height, scale) in [(1000., 760., 1.), (480., 600., 1.5)] {
        let mut reader = Reader::new(format!("{SAMPLE}\n\n").repeat(10));
        recording(&mut reader, record);
        let size = Size { width, height };
        let pixels = ((width * scale) as u32, (height * scale) as u32);
        let mut gpu = use_gpu.then(|| Gpu::offscreen(pixels.0, pixels.1).unwrap());
        let mut scene = Scene::default();
        motion(size, scale, gpu.as_mut());
        reader.resize(size);
        let mut timings = vec![];
        let mut mounted = 0;
        for step in 0..=120 {
            let start = Instant::now();
            if step > 0 {
                reader.scroll(24.);
            }
            let journal = reader.frame().unwrap();
            let damage = scene.apply(&journal).unwrap();
            if let Some(gpu) = &mut gpu {
                gpu.draw_scaled(&scene, Some(&damage), scale).unwrap();
            } else {
                let image = cpu_frame_scaled(&scene, pixels.0 as u16, pixels.1 as u16, scale);
                timings.push(start.elapsed());
                if step == 0 {
                    std::fs::write(
                        format!("target/reader-{scale}.png"),
                        image.into_png().unwrap(),
                    )
                    .unwrap();
                }
            }
            if use_gpu {
                timings.push(start.elapsed());
            }
            if step % 60 == 0
                && let Some(gpu) = &mut gpu
            {
                let retained = gpu.readback().unwrap();
                gpu.draw_scaled(&scene, None, scale).unwrap();
                let full = gpu.readback().unwrap();
                assert!(
                    retained
                        .iter()
                        .zip(full)
                        .all(|(left, right)| left.abs_diff(right) <= 1)
                );
            }
            reader.extractor.retire_through(scene.epoch);
            mounted = mounted.max(reader.view.list().rows().count());
        }
        reader.scroll(-f32::MAX);
        reader.toggle();
        let byte = reader
            .view
            .document()
            .source()
            .find("Summer Triangle")
            .unwrap()
            + 3;
        let focus = syna::edit::Caret::at(byte);
        reader.edit(syna::Command::Custom(syna::edit::Edit::Select {
            anchor: focus,
            focus,
        }));
        for step in 0..8 {
            match step {
                1 => {
                    reader.edit(syna::Command::Custom(syna::edit::Edit::Insert(
                        "test".into(),
                    )));
                }
                2 => {
                    reader.edit(syna::Command::Undo);
                }
                3 | 5 => reader.switch_colors(),
                4 | 6 => reader.switch_type(),
                7 => reader.toggle(),
                _ => {}
            }
            let journal = reader.frame().unwrap();
            let damage = scene.apply(&journal).unwrap();
            if let Some(gpu) = &mut gpu {
                gpu.draw_scaled(&scene, Some(&damage), scale).unwrap();
                let retained = gpu.readback().unwrap();
                gpu.draw_scaled(&scene, None, scale).unwrap();
                let full = gpu.readback().unwrap();
                assert!(
                    retained
                        .iter()
                        .zip(full)
                        .all(|(left, right)| left.abs_diff(right) <= 1)
                );
            } else {
                let image = cpu_frame_scaled(&scene, pixels.0 as u16, pixels.1 as u16, scale);
                if step == 4 {
                    std::fs::write(
                        format!("target/dark-{scale}.png"),
                        image.into_png().unwrap(),
                    )
                    .unwrap();
                } else if step == 0 {
                    std::fs::write(
                        format!("target/edit-{scale}.png"),
                        image.into_png().unwrap(),
                    )
                    .unwrap();
                }
            }
            reader.extractor.retire_through(scene.epoch);
        }
        timings.remove(0);
        timings.sort_unstable();
        let mut reflow = vec![];
        for step in 0..100 {
            let start = Instant::now();
            reader.resize(Size {
                width: width - (step % 20 + 1) as f32,
                ..size
            });
            reader.frame();
            reflow.push(start.elapsed());
            reader
                .extractor
                .retire_through(reader.extractor.scene().epoch);
        }
        for (name, switch) in [
            ("colors", Reader::switch_colors as fn(&mut Reader)),
            ("type", Reader::switch_type),
        ] {
            let mut samples = Vec::new();
            for _ in 0..100 {
                let start = Instant::now();
                switch(&mut reader);
                reader.frame().unwrap();
                samples.push(start.elapsed());
                reader
                    .extractor
                    .retire_through(reader.extractor.scene().epoch);
            }
            samples.sort_unstable();
            println!(
                "{width} UI {name} p50 {:?} p95 {:?} p99 {:?}",
                samples[49], samples[94], samples[98]
            );
        }
        reflow.sort_unstable();
        println!(
            "{width} @{scale} {mounted} rows scroll p50 {:?} p95 {:?} p99 {:?}, UI reflow p50 {:?} p95 {:?} p99 {:?}",
            timings[59], timings[113], timings[118], reflow[49], reflow[94], reflow[98]
        );
    }
}

fn motion(size: Size, scale: f32, mut gpu: Option<&mut Gpu>) {
    use core::time::Duration;
    let mut reader = Reader::new(SAMPLE.into());
    reader.resize(size);
    let mut model = Scene::default();
    let mut previous = Scene::default();
    let mut timings = Vec::new();
    for step in 0..=120 {
        let now = Duration::from_secs_f64(f64::from(step) / 120.);
        if step == 0 || step % 15 == 1 {
            if step != 0 {
                reader.toggle();
                if step % 30 == 1 {
                    reader.section(true);
                } else {
                    reader.section(false);
                }
            }
            if let Some(delta) = reader.frame_at(now, false).0 {
                model.apply(&delta).unwrap();
                reader.extractor.retire_through(model.epoch);
            }
        }
        let start = Instant::now();
        let sample = model.sample(now);
        let current = sample.as_ref().map_or(&model, |(scene, _)| scene);
        let damage = current.damage_since(&previous).unwrap();
        let reference = step % 15 == 8 || step % 15 == 0;
        if let Some(gpu) = gpu.as_deref_mut() {
            gpu.draw_scaled(current, Some(&damage), scale).unwrap();
            timings.push(start.elapsed());
            if reference {
                let retained = gpu.readback().unwrap();
                gpu.draw_scaled(current, None, scale).unwrap();
                assert!(
                    retained
                        .iter()
                        .zip(gpu.readback().unwrap())
                        .all(|(left, right)| left.abs_diff(right) <= 1)
                );
            }
        } else {
            let render = |scene: &Scene| {
                cpu_frame_scaled(
                    scene,
                    (size.width * scale) as u16,
                    (size.height * scale) as u16,
                    scale,
                )
            };
            let image = render(current);
            timings.push(start.elapsed());
            if reference {
                let mut recovered = Scene::default();
                recovered
                    .apply(&reader.extractor.scene().snapshot())
                    .unwrap();
                let restored = recovered.sample(now);
                let full = render(restored.as_ref().map_or(&recovered, |(scene, _)| scene));
                assert!(image.data_as_u8_slice() == full.data_as_u8_slice());
            }
        }
        previous = current.clone();
    }
    timings.remove(0);
    timings.sort_unstable();
    println!(
        "{} @{scale} motion p50 {:?} p95 {:?} p99 {:?}",
        size.width, timings[59], timings[113], timings[118]
    );
}

pub fn typing(record: bool) {
    use syna::{
        Command,
        edit::{Caret, Edit},
    };
    for count in [100, 1000, 10000] {
        let text = (0..count)
            .map(|index| {
                format!("Entry {index} with **formatting** and a [link](#section-{index}).\n\n")
            })
            .collect::<String>();
        let mut reader = Reader::new(text);
        recording(&mut reader, record);
        reader.resize(Size {
            width: 860.,
            height: 600.,
        });
        reader.frame();
        reader.toggle();
        let focus = Caret::at(5);
        reader.edit(Command::Custom(Edit::Select {
            anchor: focus,
            focus,
        }));
        reader.frame();
        let mut parse = vec![];
        let mut typing = vec![];
        let mut snapshot = vec![];
        let stats = reader.ui.layout.text_stats().unwrap();
        for step in 0..100 {
            let start = Instant::now();
            let text = reader.view.source().to_string();
            snapshot.push(start.elapsed());
            let start = Instant::now();
            let parsed = syna_markdown::Document::parse(text);
            parse.push(start.elapsed());
            assert_eq!(parsed.blocks.len(), count);
            let start = Instant::now();
            let edit = if step % 2 == 0 {
                Edit::Insert("x".into())
            } else {
                Edit::Backspace
            };
            reader.edit(Command::Custom(edit));
            reader.frame();
            typing.push(start.elapsed());
            reader
                .extractor
                .retire_through(reader.extractor.scene().epoch);
        }
        assert_eq!(
            *reader.view.document(),
            syna_markdown::Document::parse(reader.view.source().to_string())
        );
        let mut structural = vec![];
        for step in 0..100 {
            let start = Instant::now();
            let edit = if step % 2 == 0 {
                Edit::Insert("*".into())
            } else {
                Edit::Backspace
            };
            reader.edit(Command::Custom(edit));
            reader.frame();
            structural.push(start.elapsed());
            reader
                .extractor
                .retire_through(reader.extractor.scene().epoch);
        }
        structural.sort_unstable();
        println!(
            "{count} blocks, delimiter edit p50 {:?} p95 {:?} p99 {:?}",
            structural[49], structural[94], structural[98]
        );
        let shapes = reader.ui.layout.text_stats().unwrap().shapes - stats.shapes;
        snapshot.sort_unstable();
        parse.sort_unstable();
        typing.sort_unstable();
        println!(
            "{count} blocks, {shapes} shapes, snapshot p99 {:?}, parse p99 {:?}, typing p50 {:?} p95 {:?} p99 {:?}",
            snapshot[98], parse[98], typing[49], typing[94], typing[98]
        );
    }
}

/// Block the producer after each change. Only the worker can produce samples.
pub fn gpu_stall() {
    use core::time::Duration;
    use std::sync::mpsc;
    use syna::render::{Event, Worker};
    let mut reader = Reader::new(SAMPLE.into());
    reader.resize(Size {
        width: 1000.,
        height: 760.,
    });
    let mut gpu = Gpu::offscreen(1000, 760).unwrap();
    let (sender, receiver) = mpsc::channel();
    let mut worker = Worker::spawn_with_retirement(
        2,
        32 * 1024 * 1024,
        || {},
        move |scene, damage, ops| {
            let retired = gpu.draw(scene, Some(damage))?;
            sender
                .send((Instant::now(), scene.epoch, ops.len()))
                .unwrap();
            Ok(retired)
        },
    );
    let initial = reader.frame_at(worker.elapsed(), false).0.unwrap();
    worker.offer(initial).unwrap();
    receiver.recv_timeout(Duration::from_secs(10)).unwrap();
    let mut intervals = Vec::new();
    for _ in 0..6 {
        while let Some(event) = worker.poll() {
            if let Event::Retired { through } = event {
                reader.extractor.retire_through(through);
            }
        }
        reader.toggle();
        let delta = reader.frame_at(worker.elapsed(), false).0.unwrap();
        let epoch = delta.epoch;
        worker.offer(delta).unwrap();
        std::thread::sleep(Duration::from_millis(320));
        let frames = receiver.try_iter().collect::<Vec<_>>();
        assert!(frames.len() > 2 && frames.iter().all(|sample| sample.1 == epoch));
        assert!(frames[1..].iter().all(|sample| sample.2 == 0));
        intervals.extend(frames.windows(2).map(|pair| pair[1].0 - pair[0].0));
    }
    intervals.sort_unstable();
    let count = intervals.len();
    let late = intervals
        .iter()
        .filter(|&&gap| gap > Duration::from_millis(12))
        .count();
    println!(
        "{count} worker intervals during six 320 ms stalls, p50 {:?} p95 {:?} p99 {:?}, {late} over 12 ms",
        intervals[count / 2],
        intervals[count * 95 / 100],
        intervals[count * 99 / 100]
    );
}

#[cfg(feature = "inspect")]
fn inspection_fixture(record: bool) -> Reader {
    use syna::{
        Command,
        edit::{Caret, Edit},
        inspect::{Damage, History},
    };
    let mut reader = Reader::new("One short paragraph in the editor\n\nAnother paragraph".into());
    reader.history = record.then(|| History::new(8));
    reader.resize(Size {
        width: 340.,
        height: 420.,
    });
    let mut scene = Scene::default();
    let mut frame = |reader: &mut Reader| {
        let journal = reader.frame().unwrap();
        let damage = scene.apply(&journal).unwrap();
        let _image = cpu_frame_scaled(&scene, 340, 420, 1.);
        if let Some(history) = &mut reader.history {
            history.rendered(Damage::new(scene.epoch, false, &damage));
        }
        reader.extractor.retire_through(scene.epoch);
    };
    frame(&mut reader);
    reader.toggle();
    let end = Caret::at(5);
    reader.edit(Command::Custom(Edit::Select {
        anchor: end,
        focus: end,
    }));
    frame(&mut reader);
    reader.edit(Command::Custom(Edit::Insert("W".into())));
    frame(&mut reader);
    reader.edit(Command::Custom(Edit::Newline));
    frame(&mut reader);
    reader.switch_colors();
    frame(&mut reader);
    reader
}

#[cfg(feature = "inspect")]
pub fn inspect() {
    use syna::inspect::Graph;
    let reader = inspection_fixture(true);
    for record in reader.history.as_ref().unwrap().frames() {
        println!("{}", record.lines().join("\n"));
    }
    let graph = Graph::capture(&reader.ui.world);
    println!(
        "{} binding nodes   {} stale",
        graph.nodes.len(),
        graph.stale(&reader.ui.world).len()
    );
}

#[cfg(all(test, feature = "inspect"))]
#[test]
fn keystroke_wrap_replacement_and_paint_are_distinct_and_read_only() {
    use syna::core::passes;
    let reader = inspection_fixture(true);
    let baseline = inspection_fixture(false);
    let history = reader.history.as_ref().unwrap();
    let frames = history.frames();
    let edit = &frames[2];
    assert_eq!(edit.action, "insert");
    assert_eq!(edit.after.bytes, edit.before.bytes + 1);
    assert_eq!(edit.before.label, edit.after.label);
    assert!(
        edit.causes
            .iter()
            .any(|(name, mask)| *name == "text" && mask & passes::MEASURE != 0)
    );
    assert_ne!(edit.passes & passes::EXTRACT, 0);
    assert!(edit.measured_width.is_some());
    assert!(edit.bounds.unwrap().size.height > frames[1].bounds.unwrap().size.height);
    assert!(
        edit.damage
            .unwrap()
            .region
            .unwrap()
            .intersect(edit.bounds.unwrap())
            .is_some()
    );
    assert!(!edit.visuals.is_empty());
    assert!(frames[3].removed && frames[3].after.label != edit.after.label);
    assert_eq!(frames[4].counts, (0, 0));
    assert_eq!(frames[4].passes & passes::MEASURE, 0);
    assert_eq!(reader.view.selection(), baseline.view.selection());
    assert_eq!(reader.ui.input().focus(), baseline.ui.input().focus());
    assert_eq!(
        reader.ui.world.binding_stats(),
        baseline.ui.world.binding_stats()
    );
    let image = |reader: &Reader| cpu_frame_scaled(reader.extractor.scene(), 340, 420, 1.);
    assert!(image(&reader).data_as_u8_slice() == image(&baseline).data_as_u8_slice());
}

fn recording(_reader: &mut Reader, _record: bool) {
    #[cfg(feature = "inspect")]
    if _record {
        _reader.history = Some(syna::inspect::History::new(120));
    }
}

/// Measure the UI and accessibility work separately from CPU image generation.
pub fn locales() {
    use syna::host::Application;
    let mut bridge = syna::accesskit::Bridge::default();
    let mut publish = |reader: &Reader| {
        reader.semantics(&mut bridge.window);
        bridge.update(1.);
    };
    let mut reader = Reader::new(SAMPLE.into());
    reader.resize(Size {
        width: 960.,
        height: 420.,
    });
    reader.frame();
    publish(&reader);
    let mut timings = Vec::new();
    for step in 0..105 {
        let start = Instant::now();
        let language = reader.switch_language();
        reader.frame();
        publish(&reader);
        let elapsed = start.elapsed();
        if step < 5 {
            println!("{language} first switch {elapsed:?}");
            let image = cpu_frame_scaled(reader.extractor.scene(), 960, 420, 1.);
            std::fs::write(
                format!("target/reader-{language}.png"),
                image.into_png().unwrap(),
            )
            .unwrap();
        } else {
            timings.push(elapsed);
        }
        reader
            .extractor
            .retire_through(reader.extractor.scene().epoch);
        assert!(reader.frame().is_none());
    }
    timings.sort_unstable();
    println!(
        "100 cached locale switches with accessibility p50 {:?} p95 {:?} p99 {:?}",
        timings[49], timings[94], timings[98]
    );
}
