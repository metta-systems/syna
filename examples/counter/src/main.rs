use syna_core::{Component, Label, Storage, TextStyle, World};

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
    print_visible_labels(&world);

    world.set(counter, TextStyle::SIZE, 18.0).unwrap();
    world.set(toolbar, TextStyle::SIZE, 20.0).unwrap();
    world.attach(sidebar, counter).unwrap();
    world.clear(counter, TextStyle::SIZE).unwrap();
    world.reset(counter, TextStyle::SIZE).unwrap();
    world.clear(counter, TextStyle::SIZE).unwrap();
    world.despawn(toolbar);
    for count in [1, 1] {
        let text = format!("Count: {count}");
        if world.get::<Label>(counter).unwrap().text() != text {
            world.insert(counter, Label::new(text)).unwrap();
            print_visible_labels(&world);
        }
    }

    world.despawn(sidebar);
}

fn print_visible_labels(world: &World) {
    for visit in world.traversal().preorder() {
        if world.get::<Visible>(visit.entity).is_some()
            && let Some(label) = world.get::<Label>(visit.entity)
        {
            let size = world.resolve(visit.entity, TextStyle::SIZE).unwrap();
            println!("{} (size {})", label.text(), size.value);
        }
    }
}
