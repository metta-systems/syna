use crate::{SAMPLE, reader::Reader};
use std::time::Instant;
use syna::{Size, render::cpu_frame_scaled, scene::Scene, wgpu::Gpu};

pub fn run(use_gpu: bool) {
    for (width, height, scale) in [(1000., 760., 1.), (480., 600., 1.5)] {
        let mut reader = Reader::new(format!("{SAMPLE}\n\n").repeat(10));
        let size = Size { width, height };
        let pixels = ((width * scale) as u32, (height * scale) as u32);
        let mut gpu = use_gpu.then(|| Gpu::offscreen(pixels.0, pixels.1).unwrap());
        let mut scene = Scene::default();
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

pub fn typing() {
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
