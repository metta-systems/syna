use {
    core::{hint::black_box, time::Duration},
    std::time::Instant,
    syna_core::{Label, Layout, Rect, Scheduler, Size, TextStyle, VirtualList, World, passes},
};

const BOUNDS: Rect = Rect {
    x: 0.0,
    y: 0.0,
    size: Size {
        width: 320.0,
        height: 400.0,
    },
};

fn measure(
    name: &str,
    count: usize,
    world: &mut World,
    layout: &mut Layout,
    mut edit: impl FnMut(usize, &mut World, &mut Layout),
) {
    let mut samples = Vec::new();
    for frame in 0..8 {
        let start = Instant::now();
        edit(frame, world, layout);
        let mut pass_times = [0_u128; 7];
        let mut previous = None;
        let mut clock = Instant::now();
        let stats = layout
            .update_observed(
                world,
                BOUNDS,
                Duration::from_millis(frame as u64 * 16),
                |pass| {
                    let time = Instant::now();
                    if let Some(index) = previous {
                        pass_times[index] += time.duration_since(clock).as_nanos();
                    }
                    previous = Some(pass.trailing_zeros() as usize);
                    clock = time;
                },
            )
            .unwrap();
        if let Some(index) = previous {
            pass_times[index] += clock.elapsed().as_nanos();
        }
        if frame > 0 {
            samples.push((start.elapsed().as_nanos(), stats, pass_times));
        }
    }
    samples.sort_by_key(|sample| sample.0);
    let (elapsed, stats, times) = &samples[3];
    print!(
        "{name},{count},{elapsed},{},{},{},{},{},{}",
        stats.arranged,
        stats.measured,
        stats.cache_hits,
        stats.passes.iter().sum::<usize>(),
        stats.changed.len(),
        usize::from(stats.next_deadline.is_some())
    );
    for time in times {
        print!(",{time}");
    }
    println!();
}

fn workloads(count: usize) {
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut labels = Vec::new();
    for _ in 0..count {
        let viewport = world.spawn();
        layout.viewport(viewport, BOUNDS.size, 0.0);
        let label = world.spawn();
        world.attach(viewport, label).unwrap();
        world.insert(label, Label::new("Count: 0")).unwrap();
        labels.push(label);
    }
    layout.update(&mut world, BOUNDS, Duration::ZERO).unwrap();
    measure("idle", count, &mut world, &mut layout, |_, _, _| {});
    measure(
        "label",
        count,
        &mut world,
        &mut layout,
        |frame, world, _| {
            world
                .set(labels[0], Label::TEXT, format!("Count: {frame}"))
                .unwrap();
        },
    );
    measure(
        "theme",
        count,
        &mut world,
        &mut layout,
        |frame, world, _| {
            world
                .set_theme(TextStyle::SIZE, Some(15.0 + (frame % 2) as f32))
                .unwrap();
        },
    );
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut list = VirtualList::new(&mut world, 20.0);
    measure(
        "scroll",
        count,
        &mut world,
        &mut layout,
        |frame, world, layout| {
            list.show(
                world,
                layout,
                count,
                BOUNDS.size,
                frame as f32 * 20.0,
                |index| Label::new(index.to_string()),
            );
        },
    );
}

// Isolate selecting dirty rows from the subsequent work on each label.
fn selection() {
    eprintln!("visible,dirty_rows,queue_ns,scan_ns");
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut list = VirtualList::new(&mut world, 20.0);
    for visible in [20, 200, 2000] {
        list.show(
            &mut world,
            &mut layout,
            100_000,
            Size {
                width: 320.0,
                height: visible as f32 * 20.0,
            },
            0.0,
            |index| Label::new(index.to_string()),
        );
        let rows: Vec<_> = world.children(list.viewport).collect();
        for percent in [1, 10, 50, 100] {
            let dirty: Vec<_> = (0..visible)
                .filter(|index| (index * 37) % 100 < percent)
                .collect();
            let mut queue = Scheduler::default();
            let mut flags = vec![false; visible];
            let mut samples = [(0, 0); 7];
            let repetitions = 20_000 / visible;
            for sample in &mut samples {
                let start = Instant::now();
                for _ in 0..repetitions {
                    for &index in &dirty {
                        queue.invalidate(rows[index], passes::PAINT);
                    }
                    queue
                        .run(&world, Duration::ZERO, |entity, _, _| {
                            black_box(entity);
                        })
                        .unwrap();
                }
                let queue_time = start.elapsed().as_nanos();
                let start = Instant::now();
                for _ in 0..repetitions {
                    for &index in &dirty {
                        flags[index] = true;
                    }
                    for (&entity, flag) in rows.iter().zip(&mut flags) {
                        if core::mem::take(flag) && world.contains(entity) {
                            black_box(entity);
                        }
                    }
                }
                *sample = (
                    queue_time / repetitions as u128,
                    start.elapsed().as_nanos() / repetitions as u128,
                );
            }
            samples.sort_unstable_by_key(|sample| sample.0);
            let queue_ns = samples[3].0;
            samples.sort_unstable_by_key(|sample| sample.1);
            let scan_ns = samples[3].1;
            eprintln!("{visible},{},{queue_ns},{scan_ns}", dirty.len());
        }
    }
}

fn main() {
    println!(
        "workload,labels,total_ns,arranged,measured,hits,pass_visits,changed,wakeups,text_ns,measure_ns,arrange_ns,hit_ns,paint_ns,semantics_ns,extract_ns"
    );
    for count in [1_000, 10_000, 100_000] {
        workloads(count);
    }
    selection();
}
