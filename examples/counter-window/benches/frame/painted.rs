//! Change one cell in a 100-column grid. All cells are on screen.
use {
    super::{heap, report},
    core::hint::black_box,
    std::time::Instant,
    syna::{
        render::cpu_frame,
        scene::{Ids, Op, Paint, Rect, Scene, Size, Transaction, Visual},
        wgpu::Gpu,
    },
};

pub(super) fn run(samples: u32, gpu: bool) {
    let mut renderer = gpu.then(|| Gpu::offscreen(800, 800).unwrap());
    for count in [100, 1_000, 10_000] {
        let mut ids = Ids::default();
        let mut scene = Scene::default();
        let mut ops = Vec::with_capacity(count);
        for index in 0..count {
            let bounds = Rect {
                x: (index % 100 * 8) as f32,
                y: (index / 100 * 8) as f32,
                size: Size {
                    width: 8.,
                    height: 8.,
                },
            };
            ops.push(Op::Create(
                ids.allocate(),
                Visual {
                    bounds,
                    clip: bounds,
                    parent: None,
                    order: index as u64,
                    translation: [0., 0.],
                    color: 0x123456ff,
                    paint: Paint::Solid,
                },
            ));
        }
        let Op::Create(target, mut cell) = ops[count / 2].clone() else {
            unreachable!()
        };
        scene
            .apply(&Transaction {
                base: None,
                epoch: 1,
                ops,
            })
            .unwrap();
        if let Some(renderer) = &mut renderer {
            renderer.draw(&scene, None).unwrap();
        }
        let mut rows = Vec::new();
        for step in 0..=samples {
            cell.color ^= 0xffff0000;
            let journal = Transaction {
                base: Some(scene.epoch),
                epoch: scene.epoch + 1,
                ops: vec![Op::Set(target, cell.clone())],
            };
            let start = Instant::now();
            let damage = scene.apply(&journal).unwrap();
            let applied = Instant::now();
            let copy = black_box(scene.clone());
            let cloned = Instant::now();
            let items = black_box(scene.items());
            let flattened = Instant::now();
            assert_eq!(items.len(), count);
            drop(items);
            drop(copy);
            heap::reset();
            let draw = Instant::now();
            if let Some(renderer) = &mut renderer {
                renderer.draw(&scene, Some(&damage)).unwrap();
            } else {
                black_box(cpu_frame(&scene, 800, 800));
            }
            let elapsed = draw.elapsed();
            let (allocations, peak) = heap::counters();
            if step > 0 {
                rows.push([
                    (applied - start).as_nanos() as usize,
                    (cloned - applied).as_nanos() as usize,
                    (flattened - cloned).as_nanos() as usize,
                    elapsed.as_nanos() as usize,
                    allocations,
                    peak,
                ]);
            }
        }
        if let Some(renderer) = &mut renderer {
            let incremental = renderer.readback().unwrap();
            renderer.draw(&scene, None).unwrap();
            assert!(incremental == renderer.readback().unwrap());
        }
        report(
            if gpu { "gpu" } else { "cpu" },
            count,
            [
                "apply_ns",
                "clone_ns",
                "flatten_ns",
                "draw_ns",
                "allocations",
                "peak_heap_bytes",
            ],
            &mut rows,
        );
    }
}
