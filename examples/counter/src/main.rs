use std::time::Duration;
use syna_core::{Component, Label, Layout, Rect, Size, Storage, TextStyle, World};

#[derive(Debug)]
struct Visible;

impl Component for Visible {
    const STORAGE: Storage = Storage::Marker;
}

fn main() {
    let mut world = World::new();
    world.set_theme(TextStyle::SIZE, Some(14.0)).unwrap();
    let toolbar = world.spawn();
    let sidebar = world.spawn();
    let counter = world.spawn();
    world.set(toolbar, TextStyle::SIZE, 18.0).unwrap();
    world.set(sidebar, TextStyle::SIZE, 16.0).unwrap();
    world.attach(toolbar, counter).unwrap();
    world.insert(counter, Visible).unwrap();
    world.insert(counter, Label::new("Count: 0")).unwrap();
    let mut layout = Layout::default();
    update(&mut world, &mut layout);

    world.set(counter, TextStyle::SIZE, 18.0).unwrap();
    world.set(toolbar, TextStyle::SIZE, 20.0).unwrap();
    world.attach(sidebar, counter).unwrap();
    world.clear(counter, TextStyle::SIZE).unwrap();
    world.reset(counter, TextStyle::SIZE).unwrap();
    world.clear(counter, TextStyle::SIZE).unwrap();
    world.despawn(toolbar);
    for count in [1, 1] {
        world
            .set(counter, Label::TEXT, format!("Count: {count}"))
            .unwrap();
        update(&mut world, &mut layout);
    }
    world.despawn(sidebar);
}

fn update(world: &mut World, layout: &mut Layout) {
    let bounds = Rect {
        size: Size {
            width: 320.0,
            height: 48.0,
        },
        ..Rect::default()
    };
    let frame = layout.update(world, bounds, Duration::ZERO).unwrap();
    for entity in frame.changed {
        if world.get::<Visible>(entity).is_some()
            && let Some(label) = layout.label(entity)
        {
            let size = world.resolve(entity, TextStyle::SIZE).unwrap();
            println!("{} (size {})", label.accessible_name, size.value);
        }
    }
}
