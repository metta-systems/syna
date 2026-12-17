use core::time::Duration;
use std::time::Instant;
use syna_core::{Background, Layout, PaintStyle, Rect, Size, World};
use syna_extract::Extractor;

fn main() {
    let bounds = Rect {
        size: Size {
            width: 128.,
            height: 64.,
        },
        ..Rect::default()
    };
    println!("entities,workload,visited,ops,bytes,median_ns");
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
        for (name, edits, repetitions) in [
            ("initial", 0, 1),
            ("one", 1, 5),
            ("percent", count / 100, 5),
            ("idle", 0, 5),
        ] {
            let mut times = Vec::new();
            let mut metrics = (0, 0, 0);
            for iteration in 0..repetitions {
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
                times.push(start.elapsed().as_nanos());
                metrics = transaction.as_ref().map_or((0, 0, 0), |journal| {
                    (extractor.visited(), journal.ops.len(), journal.bytes())
                });
                assert_eq!(metrics.1, if name == "initial" { count } else { edits });
            }
            times.sort_unstable();
            println!(
                "{count},{name},{},{},{},{}",
                metrics.0,
                metrics.1,
                metrics.2,
                times[times.len() / 2]
            );
        }
    }
}
