use {
    super::{Chat, ListAction, Size, chat::menu::MessageCommand},
    core::time::Duration,
    std::time::Instant,
    syna::{
        Command,
        edit::{Caret, Edit},
    },
};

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
            // The localized header stays mounted while rows are recycled.
            let persistent_edges = chat.ui.world.binding_stats().edges - chat.row_binding_count();
            typing(&mut chat, count, width, scale, persistent_edges);
            let mut timings = Vec::new();
            let mut max_rows = 0;
            let mut max_entities = 0;
            let mut evaluations = 0;
            for step in 0..600 {
                let start = Instant::now();
                chat.action(ListAction::Scroll(32.));
                chat.frame(Duration::from_micros(4_000_000 + step * 8333));
                timings.push(start.elapsed());
                let rows = chat.list.rows().count();
                max_rows = max_rows.max(rows);
                max_entities = max_entities.max(chat.ui.world.traversal().preorder().len());
                let stats = chat.ui.world.binding_stats();
                evaluations += chat.ui.binding_evaluations();
                assert_eq!(stats.edges, persistent_edges + chat.row_binding_count());
                chat.extractor.retire_through(chat.extractor.scene().epoch);
            }
            assert!(chat.deadline.is_some());
            chat.ui.reduced_motion = true;
            chat.frame(Duration::from_secs(10));
            assert!(chat.deadline.is_none());
            assert!(chat.frame(Duration::from_secs(11)).is_none());
            timings.sort_unstable();
            println!(
                "{width}x{height} @{scale} {count} messages, {max_rows} rows, {max_entities} entities, {evaluations} evaluations, p50 {:?} p95 {:?} p99 {:?}",
                timings[299], timings[569], timings[593]
            );
        }
    }
}

fn typing(chat: &mut Chat, count: usize, width: f32, scale: f32, persistent_edges: usize) {
    chat.run_command(Command::Custom(MessageCommand::Edit));
    chat.edit(Command::SelectAll);
    let mut timings = Vec::new();
    let mut max_entities = 0;
    for step in 0..200 {
        let start = Instant::now();
        let text = if step % 20 == 0 { " שלום " } else { "w" };
        chat.edit(Command::Custom(Edit::Insert(text.into())));
        chat.frame(Duration::from_micros(1_000_000 + step * 8333));
        timings.push(start.elapsed());
        max_entities = max_entities.max(chat.ui.world.traversal().preorder().len());
        assert_eq!(
            chat.ui.world.binding_stats().edges,
            persistent_edges + chat.row_binding_count()
        );
        chat.extractor.retire_through(chat.extractor.scene().epoch);
    }
    timings.sort_unstable();
    println!(
        "typing {width} {count} messages, {max_entities} entities, p50 {:?} p95 {:?} p99 {:?}",
        timings[99], timings[189], timings[197]
    );
    if count == 100_000 {
        chat.edit(Command::Custom(Edit::SetValue(
            "Meeting by the lake ✅  ·  שלום  ·  مرحبا\nDoes the north shore trail still have snow?"
                .into(),
        )));
        chat.edit(Command::Custom(Edit::Select {
            anchor: Caret::at(11),
            focus: Caret::at(19),
        }));
        chat.frame(Duration::from_secs(3));
        let size = chat.extractor.scene().items()[0].bounds.size;
        let image = syna::render::cpu_frame_scaled(
            chat.extractor.scene(),
            (width * scale) as u16,
            (size.height * scale) as u16,
            scale,
        );
        std::fs::write(
            format!("target/edit-{width}.png"),
            image.into_png().unwrap(),
        )
        .unwrap();
    }
    chat.edit(Command::Custom(Edit::Cancel));
    chat.action(ListAction::First);
    chat.frame(Duration::from_millis(3500));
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
        chat.action(ListAction::First);
        chat.run_command(Command::Custom(MessageCommand::Edit));
        for step in 0..5 {
            match step {
                0 => {
                    chat.edit(Command::Custom(Edit::SetValue(
                        "Hello ✅ שלום مرحبا\nNew line".into(),
                    )));
                }
                1 => {
                    chat.edit(Command::SelectAll);
                }
                2 => chat.compose("composing", Some((3, 3)), false),
                3 => chat.compose("final", None, true),
                _ => {
                    chat.edit(Command::Custom(Edit::Cancel));
                }
            }
            let journal = chat.frame(Duration::from_secs(5 + step)).unwrap();
            let damage = scene.apply(&journal).unwrap();
            gpu.draw_scaled(&scene, Some(&damage), scale).unwrap();
            check_retained(&mut gpu, &scene, scale);
            if step == 0 {
                let caret = chat.caret_bounds().unwrap();
                let index = (((caret.y + 3.) * scale).round() as usize * (width * scale) as usize
                    + (caret.x * scale).round() as usize)
                    * 4;
                let cpu = syna::render::cpu_frame_scaled(
                    &scene,
                    (width * scale) as u16,
                    (height * scale) as u16,
                    scale,
                );
                let gpu_pixels = gpu.readback().unwrap();
                for pixels in [cpu.data_as_u8_slice(), gpu_pixels.as_slice()] {
                    assert_eq!(
                        &pixels[index..index + 4],
                        &[135, 244, 213, 255],
                        "missing caret"
                    );
                }
            }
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
