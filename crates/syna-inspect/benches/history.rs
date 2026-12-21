use {
    core::{hint::black_box, time::Duration},
    std::time::Instant,
    syna_core::{Layout, Rect, TextStyle, World},
    syna_inspect::Diagnostics,
};

fn main() {
    for count in [100, 1000, 10000] {
        let mut world = World::new();
        let mut layout = Layout::default();
        let mut signals = Vec::new();
        for _ in 0..count {
            let entity = world.spawn();
            let signal = world.signal(0u32);
            signals.push(signal);
            world
                .bind(entity, TextStyle::COLOR, move |context| {
                    context.read(signal)
                })
                .unwrap();
        }
        layout
            .update(&mut world, Rect::default(), Duration::ZERO)
            .unwrap();
        for recording in [false, true] {
            let mut diagnostics = Diagnostics::new(120);
            let mut samples = Vec::new();
            for step in 1..=101 {
                let start = Instant::now();
                if recording {
                    diagnostics.begin(&world, &mut layout);
                }
                world.set_signal(signals[0], step).unwrap();
                black_box(
                    layout
                        .update(&mut world, Rect::default(), Duration::ZERO)
                        .unwrap(),
                );
                if recording {
                    diagnostics.finish(&world, &layout, None, "color");
                }
                if step > 1 {
                    samples.push(start.elapsed());
                }
            }
            black_box(diagnostics);
            samples.sort_unstable();
            println!(
                "{count} bindings, one changed, recording {recording}, p50 {:?} p95 {:?} p99 {:?}",
                samples[49], samples[94], samples[98]
            );
        }
    }
}
