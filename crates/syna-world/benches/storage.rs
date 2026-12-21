use {
    core::{
        alloc::{GlobalAlloc, Layout},
        hint::black_box,
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    },
    std::{alloc::System, time::Instant},
    syna_world::{Component, Storage, World},
};

// Count requested heap bytes during setup in this single-threaded binary.
struct Heap;

#[global_allocator]
static HEAP: Heap = Heap;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every allocation and deallocation forwards the original layout
// and pointer to System. The counters never allocate or inspect the memory.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            ALLOCATIONS.fetch_add(1, Relaxed);
            let previous = LIVE.fetch_add(layout.size(), Relaxed);
            PEAK.fetch_max(previous + layout.size(), Relaxed);
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(pointer, layout) };
    }
}

#[derive(Debug)]
struct Field<const PAGE: usize>(u64);

impl<const PAGE: usize> Component for Field<PAGE> {
    const STORAGE: Storage = if PAGE == 0 {
        Storage::Sparse
    } else {
        Storage::Paged { page_size: PAGE }
    };
}

fn median_ns(operations: usize, mut run: impl FnMut()) -> f64 {
    let repeats = 100_000_usize.div_ceil(operations);
    run();
    let mut samples = [0; 7];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..repeats {
            run();
        }
        *sample = start.elapsed().as_nanos();
    }
    samples.sort_unstable();
    samples[3] as f64 / (operations * repeats) as f64
}

fn measure<Table>(
    name: &str,
    count: usize,
    pattern: &str,
    indices: &[usize],
    setup: impl FnOnce() -> Table,
    mut update: impl FnMut(&mut Table, usize, u64),
    scan: impl Fn(&Table) -> u64,
) {
    let baseline = LIVE.load(Relaxed);
    PEAK.store(baseline, Relaxed);
    ALLOCATIONS.store(0, Relaxed);
    let mut table = setup();
    let retained = LIVE.load(Relaxed) - baseline;
    let peak = PEAK.load(Relaxed) - baseline;
    let allocations = ALLOCATIONS.load(Relaxed);
    assert_eq!(scan(&table), indices.len() as u64);
    for stride in [100, 1] {
        let mut value = 1;
        let write = median_ns(indices.len().div_ceil(stride), || {
            value += 1;
            for &index in indices.iter().step_by(stride) {
                update(&mut table, index, value);
            }
            black_box(&table);
        });
        let read = median_ns(indices.len(), || {
            black_box(scan(black_box(&table)));
        });
        let bytes = retained as f64 / count as f64;
        println!(
            "{name},{count},{pattern},{},{bytes:.2},{peak},{allocations},{write:.2},{read:.2}",
            100 / stride
        );
    }
}

fn sparse<const PAGE: usize>(count: usize, pattern: &str, indices: &[usize]) {
    measure(
        &format!("sparse-{PAGE}"),
        count,
        pattern,
        indices,
        || {
            let mut world = World::new();
            let entities: Vec<_> = (0..count).map(|_| world.spawn()).collect();
            for &index in indices {
                world.insert(entities[index], Field::<PAGE>(1)).unwrap();
            }
            (world, entities)
        },
        |(world, entities), index, value| {
            world.insert(entities[index], Field::<PAGE>(value)).unwrap();
        },
        |(world, _)| world.iter::<Field<PAGE>>().map(|(_, field)| field.0).sum(),
    );
}

fn main() {
    println!(
        "store,entities,pattern,dirty_pct,bytes_per_entity,peak_bytes,allocations,ns_per_write,ns_per_read"
    );
    for count in [1_000, 10_000, 100_000] {
        let all: Vec<_> = (0..count).collect();
        let scattered: Vec<_> = (0..count).step_by(100).collect();
        for (pattern, indices) in [
            ("full", &all[..]),
            ("clustered", &all[count - count / 100..]),
            ("scattered", &scattered[..]),
        ] {
            sparse::<0>(count, pattern, indices);
            sparse::<256>(count, pattern, indices);
            sparse::<512>(count, pattern, indices);
            sparse::<1024>(count, pattern, indices);
        }
        measure(
            "direct",
            count,
            "full",
            &all,
            || vec![1_u64; count],
            |values, index, value| values[index] = value,
            |values| values.iter().sum(),
        );
        // One homogeneous archetype with a slot-to-row index and two columns.
        measure(
            "archetype",
            count,
            "full",
            &all,
            || {
                let rows: Vec<_> = (0..count).rev().collect();
                let entities = rows.clone();
                (rows, entities, vec![1_u64; count])
            },
            |(rows, _, values), index, value| values[rows[index]] = value,
            |(_, _, values)| values.iter().sum(),
        );
    }
}
