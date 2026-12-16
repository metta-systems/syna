use syna_core::{Component, Label, Storage, World};

#[derive(Debug)]
struct Visible;

impl Component for Visible {
    const STORAGE: Storage = Storage::Marker;
}

fn main() {
    let mut world = World::new();
    let toolbar = world.spawn();
    let sidebar = world.spawn();
    let counter = world.spawn();
    world.attach(toolbar, counter).unwrap();
    world.insert(counter, Visible).unwrap();
    world.insert(counter, Label::new("Count: 0")).unwrap();
    print_visible_labels(&world);

    world.attach(sidebar, counter).unwrap();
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
            println!("{}", label.text());
        }
    }
}
