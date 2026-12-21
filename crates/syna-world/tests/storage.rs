use {
    std::collections::{HashMap, HashSet},
    syna_world::{Component, Storage, World},
};

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
struct Value<const PAGE: usize>(u32);

impl<const PAGE: usize> Component for Value<PAGE> {
    const STORAGE: Storage = if PAGE == 0 {
        Storage::Sparse
    } else {
        Storage::Paged { page_size: PAGE }
    };
}

#[derive(Debug, PartialEq, Eq)]
struct Visible;

impl Component for Visible {
    const STORAGE: Storage = Storage::Marker;
}

#[test]
fn swap_removal_repairs_first_middle_and_last_across_pages() {
    let mut world = World::new();
    let entities: Vec<_> = (0..=1024).map(|_| world.spawn()).collect();
    for index in [0, 255, 256, 257, 1024] {
        world
            .insert(entities[index], Value::<256>(index as u32))
            .unwrap();
    }
    assert_eq!(world.get::<Value<256>>(entities[512]), None);
    for index in [0, 255, 256] {
        assert_eq!(
            world.remove(entities[index]),
            Some(Value::<256>(index as u32))
        );
        assert_eq!(world.get::<Value<256>>(entities[index]), None);
        for survivor in [257, 1024] {
            assert_eq!(
                world.get(entities[survivor]),
                Some(&Value::<256>(survivor as u32))
            );
        }
    }
}

#[test]
fn stale_handles_cannot_read_or_change_a_reused_slot() {
    let mut world = World::new();
    let old = world.spawn();
    world.insert(old, Visible).unwrap();
    world.insert(old, Value::<0>(10)).unwrap();
    assert!(world.despawn(old));
    let new = world.spawn();
    assert_ne!(new, old);
    assert!(world.iter::<Visible>().next().is_none());
    assert!(world.iter::<Value<0>>().next().is_none());
    world.insert(new, Visible).unwrap();
    world.insert(new, Value::<0>(20)).unwrap();
    assert!(!world.despawn(old));
    assert_eq!(world.get::<Visible>(old), None);
    assert_eq!(world.remove::<Visible>(old), None);
    assert_eq!(world.insert(old, Visible), Err(Visible));
    assert_eq!(world.insert(old, Value::<0>(30)), Err(Value::<0>(30)));
    assert_eq!(world.remove::<Value<0>>(old), None);
    assert_eq!(world.get(new), Some(&Value::<0>(20)));
    assert_eq!(world.remove(new), Some(Visible));
    assert_eq!(world.remove::<Visible>(new), None);
}

fn replay<const PAGE: usize>(seed: u64) {
    let mut world = World::new();
    let mut live: Vec<_> = (0..130).map(|_| world.spawn()).collect();
    let mut values = HashMap::new();
    let mut visible = HashSet::new();
    let mut random = seed;
    for step in 0..1500 {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        let index = (random >> 8) as usize % live.len();
        let entity = live[index];
        match random % 7 {
            0..=2 => {
                let value = Value::<PAGE>(step);
                assert_eq!(
                    world.insert(entity, value),
                    Ok(values.insert(entity, value))
                );
            }
            3 => assert_eq!(world.remove::<Value<PAGE>>(entity), values.remove(&entity)),
            4 => assert_eq!(
                world.insert(entity, Visible),
                Ok((!visible.insert(entity)).then_some(Visible))
            ),
            5 => assert_eq!(
                world.remove::<Visible>(entity),
                visible.remove(&entity).then_some(Visible)
            ),
            _ => {
                assert!(world.despawn(entity));
                values.remove(&entity);
                visible.remove(&entity);
                live[index] = world.spawn();
                assert!(!world.contains(entity));
            }
        }
        let context = || format!("page={PAGE}, seed={seed}, step={step}");
        for &handle in &live {
            assert_eq!(
                world.get::<Value<PAGE>>(handle),
                values.get(&handle),
                "{}",
                context()
            );
            assert_eq!(
                world.get::<Visible>(handle).is_some(),
                visible.contains(&handle),
                "{}",
                context()
            );
        }
        assert_eq!(
            world.iter::<Value<PAGE>>().count(),
            values.len(),
            "{}",
            context()
        );
        assert_eq!(
            world.iter::<Visible>().count(),
            visible.len(),
            "{}",
            context()
        );
        let mut expected = values.clone();
        expected.retain(|handle, _| visible.contains(handle));
        for (handle, value, _) in world.query_pair::<Value<PAGE>, Visible>() {
            assert_eq!(expected.remove(&handle), Some(*value), "{}", context());
        }
        assert!(expected.is_empty(), "{}", context());
    }
}

#[test]
fn seeded_mutations_match_reference_after_every_operation() {
    for seed in [42, 0x5eed] {
        replay::<0>(seed);
        replay::<16>(seed);
    }
}

#[test]
fn revisions_track_successful_writes_per_type_including_subtree_removal() {
    let mut world = World::new();
    let parent = world.spawn();
    let child = world.spawn();
    world.attach(parent, child).unwrap();
    assert_eq!(world.component_revision::<Visible>(), 0);
    world.insert(child, Visible).unwrap();
    world.insert(child, Visible).unwrap();
    world.insert(parent, Value::<256>(1)).unwrap();
    assert_eq!(world.component_revision::<Visible>(), 2);
    assert_eq!(world.component_revision::<Value<256>>(), 1);
    world.remove::<Visible>(child).unwrap();
    assert_eq!(world.remove::<Visible>(child), None);
    assert_eq!(world.component_revision::<Visible>(), 3);
    world.insert(child, Visible).unwrap();
    world.despawn(parent);
    assert!(world.insert(child, Visible).is_err());
    assert_eq!(world.component_revision::<Visible>(), 5);
    assert_eq!(world.component_revision::<Value<256>>(), 2);
}
