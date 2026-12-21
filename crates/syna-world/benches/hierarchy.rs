use {
    core::hint::black_box,
    std::time::Instant,
    syna_world::{Component, World},
};

#[derive(Debug)]
struct Value(usize);

impl Component for Value {}

fn median_ns(repetitions: usize, mut run: impl FnMut()) -> f64 {
    run();
    let mut samples = [0; 7];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..repetitions {
            run();
        }
        *sample = start.elapsed().as_nanos();
    }
    samples.sort_unstable();
    samples[3] as f64 / repetitions as f64
}

fn measure(count: usize, scattered: bool) {
    let mut world = World::new();
    let left = world.spawn();
    let right = world.spawn();
    let mut children: Vec<_> = (0..count)
        .map(|value| {
            let entity = world.spawn();
            world.insert(entity, Value(value)).unwrap();
            entity
        })
        .collect();
    if scattered {
        let mut seed = 42_u64;
        for index in (1..count).rev() {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            children.swap(index, seed as usize % (index + 1));
        }
    }
    for &child in &children {
        world.attach(left, child).unwrap();
    }
    let scans = 200_000 / count;
    let traversal = median_ns(scans, || {
        let sum: usize = world
            .traversal()
            .preorder()
            .iter()
            .map(|visit| visit.depth)
            .sum();
        black_box(sum);
    });
    let lookup = median_ns(scans, || {
        let sum: usize = world
            .traversal()
            .preorder()
            .iter()
            .filter_map(|visit| world.get::<Value>(visit.entity))
            .map(|value| value.0)
            .sum();
        black_box(sum);
    });
    let mut destination = right;
    let mut move_batch = |world: &mut World, size: usize| {
        for &child in &children[..size] {
            black_box(world.attach(destination, child).unwrap());
        }
        destination = if destination == left { right } else { left };
    };
    let edit = median_ns(1000, || move_batch(&mut world, 1));
    for batch in [1, 100] {
        let combined = median_ns(scans, || {
            move_batch(&mut world, batch);
            black_box(world.traversal().preorder());
        });
        let mut rebuilds = [0; 7];
        for elapsed in &mut rebuilds {
            move_batch(&mut world, batch);
            let start = Instant::now();
            black_box(world.traversal().preorder());
            *elapsed = start.elapsed().as_nanos();
        }
        rebuilds.sort_unstable();
        let rebuild = rebuilds[3];
        let per_edit = combined / batch as f64;
        let order = if scattered { "shuffled" } else { "sequential" };
        println!(
            "{count},{order},{batch},{edit:.1},{rebuild},{per_edit:.1},{traversal:.1},{lookup:.1}"
        );
    }
}

fn main() {
    println!(
        "children,order,batch,move_ns,rebuild_ns,move_and_rebuild_ns_per_edit,depth_scan_ns,component_scan_ns"
    );
    for count in [1_000, 10_000, 100_000] {
        measure(count, false);
        measure(count, true);
    }
}
