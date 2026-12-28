#![no_std]
extern crate alloc;
#[cfg(feature = "render")]
pub mod render;

#[cfg(feature = "widgets")]
pub mod shaping;
#[cfg(feature = "widgets")]
pub mod widgets;

use {
    alloc::{format, vec::Vec},
    core::time::Duration,
    syna_core::{
        Component, Entity, Label, LabelOutput, Layout, Rect, Size, Storage, TextStyle, World,
    },
};

#[derive(Debug)]
struct Visible;

impl Component for Visible {
    const STORAGE: Storage = Storage::Marker;
}

#[derive(Debug, PartialEq)]
pub struct Trace {
    pub output: LabelOutput,
    pub size: f32,
    pub passes: [usize; 7],
    pub wakeup: Option<Duration>,
}

/// Replay both update paths and check the same invariants on every host.
pub fn replay() -> Vec<Trace> {
    let direct = run(false);
    let bound = run(true);
    assert_eq!(direct, bound);
    let expected = [
        ("Count: 0", 18.0, [1, 3, 3, 1, 3, 1, 1]),
        ("Count: 1", 16.0, [1, 2, 2, 1, 1, 1, 1]),
        ("Count: 1", 16.0, [0; 7]),
    ];
    assert_eq!(bound.len(), expected.len());
    for (frame, (label, size, passes)) in bound.iter().zip(expected) {
        assert_eq!(frame.output.accessible_name, label);
        assert_eq!(frame.size, size);
        assert_eq!(frame.passes, passes);
        assert_eq!(frame.wakeup, None);
    }
    bound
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
    let mut trace = alloc::vec![update(&mut world, &mut layout, counter)];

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

#[test]
fn reparenting_changes_label_bounds_and_repeating_a_write_keeps_them() {
    let frames = replay();
    assert_eq!(frames[0].output.bounds.size.width, 72.0);
    assert_eq!(frames[1].output.bounds.size.width, 64.0);
    assert_eq!(frames[2].output.bounds, frames[1].output.bounds);
}
