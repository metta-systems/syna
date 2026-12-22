use {
    core::hint::black_box,
    std::time::Instant,
    syna_theme::{Colors, Theme},
    syna_world::{Property, World},
};

fn measure<T: Copy + 'static>(
    name: &str,
    property: &'static Property<Theme, T>,
    values: [T; 2],
    count: usize,
    overrides: usize,
) {
    let mut world = World::new();
    let root = world.spawn();
    for index in 0..100 {
        let group = world.spawn();
        world.attach(root, group).unwrap();
        if index < overrides {
            world.set(group, property, values[0]).unwrap();
        }
        for _ in 1..count / 100 {
            let child = world.spawn();
            world.attach(group, child).unwrap();
        }
    }
    drop(world.drain_property_changes());
    let mut samples = Vec::new();
    for step in 0..101 {
        let start = Instant::now();
        world.set_theme(property, Some(values[step % 2])).unwrap();
        let changes = world.drain_property_changes().count();
        if step != 0 {
            samples.push(start.elapsed());
            assert_eq!(changes, 1 + count * (100 - overrides) / 100);
        }
    }
    samples.sort_unstable();
    let start = Instant::now();
    for _ in 0..1000 {
        assert_eq!(
            world
                .set_theme(property, Some(black_box(values[0])))
                .unwrap(),
            0
        );
    }
    println!(
        "{name} {count} {overrides}% overridden p50 {:?} p95 {:?} p99 {:?} idle {:?}",
        samples[49],
        samples[94],
        samples[98],
        start.elapsed() / 1000
    );
}

fn preset(count: usize) {
    let mut world = World::new();
    let root = world.spawn();
    for _ in 1..count {
        let entity = world.spawn();
        world.attach(root, entity).unwrap();
    }
    Colors::LIGHT.apply(&mut world).unwrap();
    drop(world.drain_property_changes());
    let mut samples = Vec::new();
    for step in 0..100 {
        let colors = if step % 2 == 0 {
            Colors::DARK
        } else {
            Colors::LIGHT
        };
        let start = Instant::now();
        colors.apply(&mut world).unwrap();
        let changes = world.drain_property_changes().count();
        samples.push(start.elapsed());
        assert_eq!(changes, 17 * count);
    }
    samples.sort_unstable();
    println!(
        "full palette {count} p50 {:?} p95 {:?} p99 {:?} over {}",
        samples[49],
        samples[94],
        samples[98],
        samples
            .iter()
            .filter(|sample| sample.as_nanos() * 120 > 1_000_000_000)
            .count()
    );
}

fn main() {
    for count in [1000, 10000, 100000] {
        preset(count);
        for overrides in [0, 90] {
            measure(
                "paint",
                Theme::TEXT,
                [0x123456ff, 0xffffffff],
                count,
                overrides,
            );
            measure("type", Theme::SCALE, [1., 1.2], count, overrides);
        }
    }
}
