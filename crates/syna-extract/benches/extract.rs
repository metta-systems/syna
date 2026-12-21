use {
    core::time::Duration,
    std::time::Instant,
    syna_core::{Background, Layout, PaintStyle, Rect, Size, World},
    syna_extract::Extractor,
};

fn main() {
    let bounds = Rect {
        size: Size {
            width: 128.,
            height: 64.,
        },
        ..Rect::default()
    };
    println!("entities,workload,visited,ops,bytes,median_ns,p95_ns,p99_ns,over");
    for count in [1_000, 10_000, 100_000] {
        let mut world = World::new();
        let mut layout = Layout::default();
        let mut extractor = Extractor::default();
        let mut entities = Vec::new();
        for _ in 0..count {
            let entity = world.spawn();
            world
                .set(
                    entity,
                    PaintStyle::BACKGROUND,
                    Background {
                        bounds: None,
                        color: 0xff,
                    },
                )
                .unwrap();
            entities.push(entity);
        }
        for (name, edits) in [
            ("initial", 0),
            ("one", 1),
            ("percent", count / 100),
            ("idle", 0),
        ] {
            let mut times = Vec::new();
            let mut metrics = (0, 0, 0);
            for iteration in 0..=100 {
                if name == "initial" {
                    extractor = Extractor::default();
                }
                for &entity in &entities[..edits] {
                    let color = if name == "one" {
                        0xff00ff + iteration
                    } else {
                        0x8800ff + iteration
                    };
                    world
                        .set(
                            entity,
                            PaintStyle::BACKGROUND,
                            Background {
                                bounds: None,
                                color,
                            },
                        )
                        .unwrap();
                }
                let frame = layout.update(&mut world, bounds, Duration::ZERO).unwrap();
                let start = Instant::now();
                let transaction = extractor.extract(&world, &layout, &frame).unwrap();
                if iteration > 0 {
                    times.push(start.elapsed().as_nanos());
                }
                metrics = transaction.as_ref().map_or((0, 0, 0), |journal| {
                    (extractor.visited(), journal.ops.len(), journal.bytes())
                });
                assert_eq!(metrics.1, if name == "initial" { count } else { edits });
            }
            times.sort_unstable();
            println!(
                "{count},{name},{},{},{},{},{},{},{}",
                metrics.0,
                metrics.1,
                metrics.2,
                times[49],
                times[94],
                times[98],
                times
                    .iter()
                    .filter(|&&time| time * 120 > 1_000_000_000)
                    .count()
            );
        }
    }
}
