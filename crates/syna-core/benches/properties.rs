use {
    core::hint::black_box,
    std::time::Instant,
    syna_core::{TextStyle, World},
};

fn measure(count: usize, percent: usize) {
    let mut world = World::new();
    let root = world.spawn();
    let groups = count / 10;
    for index in 0..groups {
        let group = world.spawn();
        world.attach(root, group).unwrap();
        if index % 100 < percent {
            world.set(group, TextStyle::SIZE, 18.0).unwrap();
        }
        for _ in 0..9 {
            let child = world.spawn();
            world.attach(group, child).unwrap();
        }
    }
    world.set_theme(TextStyle::SIZE, Some(15.0)).unwrap();
    world.drain_property_changes().count();
    let mut samples = [0; 7];
    let mut visits = 0;
    let mut changed = 0;
    for (index, sample) in samples.iter_mut().enumerate() {
        let size = if index % 2 == 0 { 16.0 } else { 15.0 };
        let start = Instant::now();
        visits = world
            .set_theme(TextStyle::SIZE, Some(black_box(size)))
            .unwrap();
        *sample = start.elapsed().as_nanos();
        changed = world
            .drain_property_changes()
            .filter(|event| event.value_changed)
            .count();
        assert_eq!(changed, 1 + count - count * percent / 100);
        assert_eq!(visits, changed + groups * percent / 100);
    }
    samples.sort_unstable();
    println!("{count},{percent},{visits},{changed},{}", samples[3]);
}

fn main() {
    println!("descendants,override_pct,visited_including_root,changed_including_root,median_ns");
    for count in [1_000, 10_000, 100_000] {
        for percent in [0, 10, 50, 90, 100] {
            measure(count, percent);
        }
    }
}
