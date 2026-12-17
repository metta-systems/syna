use core::time::Duration;
use std::time::Instant;
use syna_core::{Background, Layout, PaintStyle, Rect, Size, World};
use syna_extract::Extractor;
use syna_input::{Button, Dispatcher, Event, Input, Interactive, PointerChange};

fn main() {
    println!("controls,visits,depth,median_dispatch_us,median_input_to_commit_us");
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
            let stats = layout.update(world, frame, Duration::ZERO).unwrap();
            extractor.extract(world, &layout, &stats).unwrap().unwrap();
            dispatcher.commit(world, &layout);
        };
        commit(&mut world, &mut dispatcher, 0xff);
        let mut dispatch_times = Vec::new();
        let mut commit_times = Vec::new();
        for iteration in 1..=11 {
            let send = |dispatcher: &mut Dispatcher, world: &mut World, change| {
                dispatcher.dispatch(
                    world,
                    &Event {
                        at: Duration::ZERO,
                        modifiers: Default::default(),
                        input: Input::Pointer {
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
            dispatch_times.push(start.elapsed());
            assert_eq!(result.activated, Some(target));
            assert_eq!((result.visits, result.depth), (count, 1));
            commit(&mut world, &mut dispatcher, iteration << 8 | 0xff);
            commit_times.push(start.elapsed());
        }
        dispatch_times.sort();
        commit_times.sort();
        println!(
            "{count},{count},1,{:.3},{:.3}",
            dispatch_times[5].as_secs_f64() * 1e6,
            commit_times[5].as_secs_f64() * 1e6
        );
    }
}
