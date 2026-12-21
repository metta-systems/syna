use {
    core::{hint::black_box, time::Duration},
    std::time::Instant,
    syna_core::{Label, Layout, Rect, Size, TextStyle, World},
};

fn main() {
    let bounds = Rect {
        size: Size {
            width: 320.,
            height: 240.,
        },
        ..Default::default()
    };
    for count in [1_000, 10_000, 100_000] {
        let mut world = World::new();
        let mut layout = Layout::default();
        let mut labels = Vec::new();
        for _ in 0..count / 2 {
            let root = world.spawn();
            layout.viewport(root, bounds.size, 0.);
            let label = world.spawn();
            world.attach(root, label).unwrap();
            world.insert(label, Label::new("example")).unwrap();
            labels.push(label);
        }
        layout.update(&mut world, bounds, Duration::ZERO).unwrap();
        for recording in [false, true] {
            if recording && !cfg!(feature = "inspect") {
                continue;
            }
            for dirty in [0, 1, labels.len() / 100] {
                let mut samples = Vec::new();
                for step in 0..101 {
                    let start = Instant::now();
                    #[cfg(feature = "inspect")]
                    if recording {
                        layout.begin_trace();
                    }
                    for &entity in &labels[..dirty] {
                        world
                            .set(entity, TextStyle::COLOR, if step % 2 == 0 { 1 } else { 2 })
                            .unwrap();
                    }
                    black_box(layout.update(&mut world, bounds, Duration::ZERO).unwrap());
                    if step != 0 {
                        samples.push(start.elapsed());
                    }
                }
                samples.sort_unstable();
                println!(
                    "{count} entities {dirty} dirty recording {recording} p50 {:?} p95 {:?} p99 {:?}",
                    samples[49], samples[94], samples[98]
                );
            }
        }
    }
}
