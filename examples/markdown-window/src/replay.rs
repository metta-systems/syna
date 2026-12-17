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
            mounted = mounted.max(reader.list.rows().count());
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
        reflow.sort_unstable();
        println!(
            "{width} @{scale} {mounted} rows scroll p50 {:?} p95 {:?} p99 {:?}, UI reflow p50 {:?} p95 {:?} p99 {:?}",
            timings[59], timings[113], timings[118], reflow[49], reflow[94], reflow[98]
        );
    }
}
