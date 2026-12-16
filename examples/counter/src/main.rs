use std::time::Duration;
use syna_core::{
    Component, Entity, Label, LabelOutput, Layout, Rect, Size, Storage, TextStyle, World,
};

#[derive(Debug)]
struct Visible;

impl Component for Visible {
    const STORAGE: Storage = Storage::Marker;
}

#[derive(Debug, PartialEq)]
struct Trace {
    output: LabelOutput,
    size: f32,
    passes: [usize; 7],
    wakeup: Option<Duration>,
}

fn main() {
    let direct = run(false);
    let bound = run(true);
    assert_eq!(direct, bound);
    assert_eq!(bound.last().unwrap().passes, [0; 7]);
    for frame in bound {
        println!(
            "{} (size {}) {:?} passes {:?} wakeup {:?}",
            frame.output.accessible_name,
            frame.size,
            frame.output.bounds,
            frame.passes,
            frame.wakeup
        );
    }
}

fn run(bound: bool) -> Vec<Trace> {
    let mut world = World::new();
    world.set_theme(TextStyle::SIZE, Some(14.0)).unwrap();
    let toolbar = world.spawn();
    let sidebar = world.spawn();
    let counter = world.spawn();
    world.set(toolbar, TextStyle::SIZE, 18.0).unwrap();
    world.set(sidebar, TextStyle::SIZE, 16.0).unwrap();
    world.attach(toolbar, counter).unwrap();
    world.insert(counter, Visible).unwrap();
    let signal = bound.then(|| world.signal(0));
    if let Some(count) = signal {
        world
            .bind(counter, Label::TEXT, move |context| {
                Ok(format!("Count: {}", context.read(count)?))
            })
            .unwrap();
    } else {
        world.insert(counter, Label::new("Count: 0")).unwrap();
    }
    let mut layout = Layout::default();
    let mut trace = vec![update(&mut world, &mut layout, counter)];

    world.set(counter, TextStyle::SIZE, 18.0).unwrap();
    world.set(toolbar, TextStyle::SIZE, 20.0).unwrap();
    world.attach(sidebar, counter).unwrap();
    world.clear(counter, TextStyle::SIZE).unwrap();
    world.reset(counter, TextStyle::SIZE).unwrap();
    world.clear(counter, TextStyle::SIZE).unwrap();
    world.despawn(toolbar);
    for count in [1, 1] {
        if let Some(signal) = signal {
            world.set_signal(signal, count).unwrap()
        } else {
            world
                .set(counter, Label::TEXT, format!("Count: {count}"))
                .unwrap();
        }
        trace.push(update(&mut world, &mut layout, counter));
    }
    world.despawn(sidebar);
    trace
}

fn update(world: &mut World, layout: &mut Layout, counter: Entity) -> Trace {
    let bounds = Rect {
        size: Size {
            width: 320.0,
            height: 48.0,
        },
        ..Rect::default()
    };
    let frame = layout.update(world, bounds, Duration::ZERO).unwrap();
    assert!(world.get::<Visible>(counter).is_some());
    let output = layout.label(counter).unwrap().clone();
    assert_eq!(
        output.accessible_name,
        world.resolve(counter, Label::TEXT).unwrap().value
    );
    Trace {
        output,
        size: world.resolve(counter, TextStyle::SIZE).unwrap().value,
        passes: frame.passes,
        wakeup: frame.next_deadline,
    }
}
