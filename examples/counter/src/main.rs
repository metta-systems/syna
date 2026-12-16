use syna_core::{Component, Label, Storage, World};

#[derive(Debug)]
struct Visible;

impl Component for Visible {
    const STORAGE: Storage = Storage::Marker;
}

fn main() {
    let mut world = World::new();
    let counter = world.spawn();
    world.insert(counter, Visible).unwrap();
    world.insert(counter, Label::new("Count: 0")).unwrap();
    print_visible_labels(&world);

    for count in [1, 1] {
        let text = format!("Count: {count}");
        if world.get::<Label>(counter).unwrap().text() != text {
            world.insert(counter, Label::new(text)).unwrap();
            print_visible_labels(&world);
        }
    }

    world.despawn(counter);
}

fn print_visible_labels(world: &World) {
    for (_, label, _) in world.query_pair::<Label, Visible>() {
        println!("{}", label.text());
    }
}
