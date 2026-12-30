use {
    core::time::Duration,
    std::time::Instant,
    syna_core::{Background, Layout, PaintStyle, Rect, Size, World},
    syna_extract::Extractor,
    syna_input::{Button, Dispatcher, Event, Input, Interactive, PointerChange},
};

fn main() {
    println!("controls,samples,stage,p50_ns,p95_ns,p99_ns");
    for count in [1000, 10000, 100000] {
        let mut world = World::new();
        let mut layout = Layout::default();
        let mut extractor = Extractor::default();
        let mut dispatcher = Dispatcher::default();
        let frame = Rect {
            size: Size {
                width: 100.,
                height: 50.,
            },
            ..Default::default()
        };
        let target = world.spawn();
        world.insert(target, Interactive::default()).unwrap();
        for _ in 1..count {
            let entity = world.spawn();
            world.insert(entity, Interactive::default()).unwrap();
            world
                .set(entity, PaintStyle::TRANSLATION, [50., 0.])
                .unwrap();
        }
        let mut commit = |world: &mut World, dispatcher: &mut Dispatcher, color| {
            let start = Instant::now();
            world
                .set(
                    target,
                    PaintStyle::BACKGROUND,
                    Background {
                        bounds: None,
                        color,
                    },
                )
                .unwrap();
            let edited = Instant::now();
            let stats = layout.update(world, frame, Duration::ZERO).unwrap();
            let laid_out = Instant::now();
            extractor.extract(world, &layout, &stats).unwrap().unwrap();
            let extracted = Instant::now();
            dispatcher.commit(world, &layout);
            [
                edited - start,
                laid_out - edited,
                extracted - laid_out,
                extracted.elapsed(),
            ]
        };
        commit(&mut world, &mut dispatcher, 0xff);
        let mut samples = Vec::with_capacity(101);
        for iteration in 1..=101 {
            let send = |dispatcher: &mut Dispatcher, world: &mut World, change| {
                dispatcher.dispatch(
                    world,
                    &Event {
                        at: Duration::ZERO,
                        modifiers: Default::default(),
                        input: Input::Pointer {
                            kind: Default::default(),
                            id: 0,
                            position: [10., 10.],
                            change,
                        },
                    },
                    |_, _, _| {},
                )
            };
            send(
                &mut dispatcher,
                &mut world,
                PointerChange::Down(Button::Primary),
            );
            let start = Instant::now();
            let result = send(
                &mut dispatcher,
                &mut world,
                PointerChange::Up(Button::Primary),
            );
            let dispatch = start.elapsed();
            assert_eq!(result.activated, Some(target));
            assert_eq!((result.visits, result.depth), (count, 1));
            let [edit, layout, extraction, geometry] =
                commit(&mut world, &mut dispatcher, iteration << 8 | 0xff);
            assert_eq!(dispatcher.commit_visits(), 0);
            samples.push([
                dispatch,
                edit,
                layout,
                extraction,
                geometry,
                start.elapsed(),
            ]);
        }
        for (index, stage) in [
            "dispatch",
            "edit",
            "layout",
            "extraction",
            "geometry",
            "total",
        ]
        .iter()
        .enumerate()
        {
            samples.sort_unstable_by_key(|sample| sample[index]);
            let percentile =
                |rank: usize| samples[(rank * samples.len()).div_ceil(100) - 1][index].as_nanos();
            println!(
                "{count},{},{stage},{},{},{}",
                samples.len(),
                percentile(50),
                percentile(95),
                percentile(99)
            );
        }
    }
}
