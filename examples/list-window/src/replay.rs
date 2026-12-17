use super::{Chat, ListAction, Size};
use core::time::Duration;
use std::time::Instant;

pub fn run() {
    for (width, height, scale) in [(640., 760., 1.), (400., 540., 1.5)] {
        for count in [1_000, 10_000, 100_000] {
            let mut chat = Chat::new(count);
            chat.resize(Size { width, height });
            chat.frame(Duration::ZERO);
            chat.frame(Duration::from_secs(1));
            if count == 100_000 {
                let image = syna::render::cpu_frame_scaled(
                    chat.extractor.scene(),
                    (width * scale) as u16,
                    (height * scale) as u16,
                    scale,
                );
                std::fs::write(
                    format!("target/chat-{width}.png"),
                    image.into_png().unwrap(),
                )
                .unwrap();
            }
            let mut timings = Vec::new();
            let mut max_rows = 0;
            let mut max_entities = 0;
            let mut evaluations = 0;
            for step in 0..600 {
                let start = Instant::now();
                chat.action(ListAction::Scroll(32.));
                chat.frame(Duration::from_micros(1_000_000 + step * 8333));
                timings.push(start.elapsed());
                let rows = chat.list.rows().count();
                max_rows = max_rows.max(rows);
                max_entities = max_entities.max(chat.ui.world.traversal().preorder().len());
                let stats = chat.ui.world.binding_stats();
                evaluations += chat.ui.binding_evaluations();
                assert_eq!(stats.edges, rows);
                chat.extractor.retire_through(chat.extractor.scene().epoch);
            }
            assert!(chat.deadline.is_some());
            chat.ui.reduced_motion = true;
            chat.frame(Duration::from_secs(8));
            assert!(chat.deadline.is_none());
            assert!(chat.frame(Duration::from_secs(9)).is_none());
            timings.sort_unstable();
            println!(
                "{width}x{height} @{scale} {count} messages, {max_rows} rows, {max_entities} entities, {evaluations} evaluations, p50 {:?} p95 {:?} p99 {:?}",
                timings[299], timings[569], timings[593]
            );
        }
    }
}

/// Synchronous offscreen replay includes scene application and GPU completion.
pub fn gpu() {
    for (width, height, scale) in [(640., 760., 1.), (400., 540., 1.5)] {
        let mut chat = Chat::new(100_000);
        chat.resize(Size { width, height });
        let mut scene = syna::scene::Scene::default();
        let mut gpu =
            syna::wgpu::Gpu::offscreen((width * scale) as u32, (height * scale) as u32).unwrap();
        let mut timings = Vec::new();
        for step in 0..=200 {
            let start = Instant::now();
            if step > 0 {
                chat.action(ListAction::Scroll(32.))
            }
            let journal = chat.frame(Duration::from_micros(step * 8333)).unwrap();
            let damage = scene.apply(&journal).unwrap();
            gpu.draw_scaled(&scene, Some(&damage), scale).unwrap();
            if step > 0 {
                timings.push(start.elapsed())
            }
            chat.extractor.retire_through(scene.epoch);
            if step == 0 {
                let image = gpu.readback().unwrap();
                let attachment = scene
                    .items()
                    .into_iter()
                    .find(|item| matches!(item.visual.paint, syna::scene::Paint::Image { .. }))
                    .unwrap();
                let x = ((attachment.bounds.x + 10.) * scale) as usize;
                let y = ((attachment.bounds.y + 5.) * scale) as usize;
                let index = (y * (width * scale) as usize + x) * 4;
                assert!(
                    image[index] > 180 && image[index + 1] < 150,
                    "missing sunset image"
                );
            }
        }
        check_retained(&mut gpu, &scene, scale);
        // Keep popup checks outside the scroll timings.
        chat.context_at([width - 10., 75.]);
        for step in 0..3 {
            match step {
                1 => chat.action(ListAction::Scroll(4.)),
                2 => chat.dismiss(),
                _ => {}
            }
            let journal = chat.frame(Duration::from_secs(2 + step)).unwrap();
            assert_eq!(chat.menu.is_some(), step != 2);
            let damage = scene.apply(&journal).unwrap();
            gpu.draw_scaled(&scene, Some(&damage), scale).unwrap();
            check_retained(&mut gpu, &scene, scale);
        }
        timings.sort_unstable();
        println!(
            "{width}x{height} @{scale} UI through GPU completion p50 {:?} p95 {:?} p99 {:?}",
            timings[99], timings[189], timings[197]
        );
    }
}

fn check_retained(gpu: &mut syna::wgpu::Gpu, scene: &syna::scene::Scene, scale: f32) {
    let retained = gpu.readback().unwrap();
    gpu.draw_scaled(scene, None, scale).unwrap();
    // Repeated Metal full redraws can differ by one quantization step.
    let full = gpu.readback().unwrap();
    let error = retained
        .iter()
        .zip(&full)
        .map(|(left, right)| left.abs_diff(*right))
        .max()
        .unwrap();
    assert!(
        error <= 1,
        "retained frame differs by {error} channel levels"
    );
}
