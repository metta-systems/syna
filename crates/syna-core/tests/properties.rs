use syna_core::{Entity, Local, PropertyError, Source, TextStyle, Tooltip, World, passes};

const SIZE_WORK: u32 = passes::TEXT | passes::MEASURE | passes::PAINT;

#[test]
fn equal_override_survives_move_and_reset_bypasses_the_parent() {
    let mut world = World::new();
    let [toolbar, sidebar, label] = core::array::from_fn(|_| world.spawn());
    world.set_theme(TextStyle::SIZE, Some(14.0)).unwrap();
    world.set(toolbar, TextStyle::SIZE, 18.0).unwrap();
    world.set(sidebar, TextStyle::SIZE, 16.0).unwrap();
    world.attach(toolbar, label).unwrap();
    let size = |world: &World| world.resolve(label, TextStyle::SIZE).unwrap();
    assert_eq!(size(&world).source, Source::Local(toolbar));
    world.drain_property_changes().count();

    world.set(label, TextStyle::SIZE, 18.0).unwrap();
    let events: Vec<_> = world.drain_property_changes().collect();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].previous, Some(Source::Local(toolbar)));
    assert_eq!(events[0].current, Some(Source::Local(label)));
    assert!(!events[0].value_changed);
    assert_eq!(events[0].affects, 0);

    world.set(toolbar, TextStyle::SIZE, 20.0).unwrap();
    world.attach(sidebar, label).unwrap();
    assert_eq!(size(&world).value, 18.0);
    assert!(
        world
            .drain_property_changes()
            .all(|change| change.entity == toolbar)
    );
    world.clear(label, TextStyle::SIZE).unwrap();
    assert_eq!(size(&world).value, 16.0);
    assert_eq!(size(&world).source, Source::Local(sidebar));
    world.reset(label, TextStyle::SIZE).unwrap();
    assert_eq!(size(&world).value, 14.0);
    world.set_theme(TextStyle::SIZE, Some(15.0)).unwrap();
    assert_eq!(size(&world).value, 15.0);
    world.clear(label, TextStyle::SIZE).unwrap();
    assert_eq!(size(&world).value, 16.0);
    let events: Vec<_> = world.drain_property_changes().collect();
    assert_eq!(events.len(), 4);
    assert!(
        events
            .iter()
            .all(|change| change.entity == label && change.affects == SIZE_WORK)
    );
}

#[test]
fn component_edits_validate_atomically_and_report_only_changed_fields() {
    let mut world = World::new();
    let label = world.spawn();
    world.set(label, TextStyle::COLOR, 0xff00ffff).unwrap();
    let changes: Vec<_> = world.drain_property_changes().collect();
    assert_eq!(changes.len(), 1);
    assert_eq!(changes[0].property, TextStyle::COLOR.id());
    assert_eq!(changes[0].affects, passes::PAINT);
    world.set(label, TextStyle::COLOR, 0xff00ffff).unwrap();
    for invalid in [f32::NAN, f32::INFINITY, 0.0, -1.0] {
        assert_eq!(
            world.set(label, TextStyle::SIZE, invalid),
            Err(PropertyError::InvalidValue)
        );
        assert_eq!(
            world.set_theme(TextStyle::SIZE, Some(invalid)),
            Err(PropertyError::InvalidValue)
        );
        assert_eq!(
            world.edit::<TextStyle>(label, |style| {
                style.color = Local::Reset;
                style.size = Local::Value(invalid);
            }),
            Err(PropertyError::InvalidValue)
        );
    }
    assert_eq!(
        world.resolve(label, TextStyle::COLOR).unwrap().value,
        0xff00ffff
    );
    assert_eq!(
        world.resolve(label, TextStyle::SIZE).unwrap().source,
        Source::Default
    );
    assert_eq!(world.drain_property_changes().count(), 0);
    world
        .edit::<TextStyle>(label, |style| style.size = Local::Value(19.0))
        .unwrap();
    assert_eq!(
        world
            .drain_property_changes()
            .map(|change| change.affects)
            .collect::<Vec<_>>(),
        [SIZE_WORK]
    );
}

#[test]
fn tooltip_availability_is_observable_without_paint() {
    let mut world = World::new();
    let label = world.spawn();
    assert_eq!(world.resolve(label, Tooltip::TEXT), None);
    world
        .insert(label, Tooltip(Local::Value("Save".into())))
        .unwrap();
    world.remove::<Tooltip>(label).unwrap();
    let changes: Vec<_> = world.drain_property_changes().collect();
    assert_eq!(changes.len(), 2);
    assert_eq!(changes[0].previous, None);
    assert_eq!(changes[1].current, None);
    assert!(
        changes
            .iter()
            .all(|change| change.property == Tooltip::TEXT.id()
                && change.value_changed
                && change.affects == 0)
    );
    world.despawn(label);
    world.spawn();
    assert_eq!(
        world.set(label, TextStyle::SIZE, 15.0),
        Err(PropertyError::Stale)
    );
}

fn reference_size(world: &World, entity: Entity, theme: f32) -> (f32, Source) {
    let mut cursor = Some(entity);
    while let Some(node) = cursor {
        match world.get::<TextStyle>(node).map(|style| &style.size) {
            Some(Local::Value(value)) => return (*value, Source::Local(node)),
            Some(Local::Reset) => {
                return (
                    theme,
                    Source::Reset {
                        entity: node,
                        themed: true,
                    },
                );
            }
            _ => cursor = world.parent(node),
        }
    }
    (theme, Source::Theme)
}

#[test]
fn propagated_changes_match_fresh_ancestor_walks() {
    let mut world = World::new();
    let nodes: Vec<_> = (0..63).map(|_| world.spawn()).collect();
    for index in 1..nodes.len() {
        world.attach(nodes[(index - 1) / 2], nodes[index]).unwrap();
    }
    let mut theme = 14.0;
    world.set_theme(TextStyle::SIZE, Some(theme)).unwrap();
    world.drain_property_changes().count();
    let mut previous = vec![(theme, Source::Theme); nodes.len()];
    for step in 0..200 {
        let entity = nodes[step * 17 % nodes.len()];
        match step % 8 {
            0 => {
                theme += 1.0;
                world.set_theme(TextStyle::SIZE, Some(theme)).unwrap();
            }
            1 => {
                world
                    .attach(nodes[step % 15], nodes[31 + step % 32])
                    .unwrap();
            }
            2 => world.reset(entity, TextStyle::SIZE).unwrap(),
            3 => {
                world.remove::<TextStyle>(entity);
            }
            4 => world.clear(entity, TextStyle::SIZE).unwrap(),
            _ => world.set(entity, TextStyle::SIZE, 16.0).unwrap(),
        }
        let mut events: Vec<_> = world.drain_property_changes().collect();
        for (index, &node) in nodes.iter().enumerate() {
            let expected = reference_size(&world, node, theme);
            let actual = world.resolve(node, TextStyle::SIZE).unwrap();
            assert_eq!((actual.value, actual.source), expected);
            if previous[index] != expected {
                let position = events
                    .iter()
                    .position(|event| event.entity == node)
                    .unwrap();
                let event = events.swap_remove(position);
                assert_eq!(event.previous, Some(previous[index].1));
                assert_eq!(event.current, Some(expected.1));
                assert_eq!(event.value_changed, previous[index].0 != expected.0);
                previous[index] = expected;
            }
        }
        assert!(events.is_empty(), "step {step}: {events:?}");
    }
}

#[test]
fn descriptor_controls_equality_for_custom_metadata() {
    use syna_core::{Component, Property, PropertyRegistry};

    #[derive(Clone, Default)]
    struct Shortcut(Local<String>);

    static KEY: Property<Shortcut, String> = Property {
        name: "key",
        read: |shortcut| &shortcut.0,
        write: |shortcut| &mut shortcut.0,
        default: None,
        inherit: false,
        validate: |key| !key.is_empty(),
        equal: |left, right| left.eq_ignore_ascii_case(right),
        affects: 0,
    };
    impl Component for Shortcut {
        fn register_properties(registry: &mut PropertyRegistry<Self>) {
            registry.register(&KEY);
        }
    }

    let mut world = World::new();
    let label = world.spawn();
    world.set(label, &KEY, "Save".to_owned()).unwrap();
    world.set(label, &KEY, "SAVE".to_owned()).unwrap();
    assert_eq!(world.drain_property_changes().count(), 1);
    assert_eq!(world.resolve(label, &KEY).unwrap().value, "SAVE");
    assert!(
        world
            .insert(label, Shortcut(Local::Value(String::new())))
            .is_err()
    );
    assert_eq!(world.resolve(label, &KEY).unwrap().value, "SAVE");
    assert_eq!(world.drain_property_changes().count(), 0);
}

#[test]
fn replacing_and_clearing_one_theme_preserves_other_overrides() {
    let mut world = World::new();
    let label = world.spawn();
    assert_eq!(
        world.resolve(label, TextStyle::SIZE).unwrap().source,
        Source::Default
    );
    world.set_theme(TextStyle::SIZE, Some(18.)).unwrap();
    world.set_theme(TextStyle::COLOR, Some(0x123456ff)).unwrap();
    world.set_theme(TextStyle::SIZE, Some(20.)).unwrap();
    world.set_theme(TextStyle::SIZE, None).unwrap();
    assert_eq!(
        world.resolve(label, TextStyle::COLOR).unwrap().value,
        0x123456ff
    );
    world.reset(label, TextStyle::COLOR).unwrap();
    world.set_theme(TextStyle::COLOR, None).unwrap();
    assert_eq!(
        world.resolve(label, TextStyle::COLOR).unwrap().source,
        Source::Reset {
            entity: label,
            themed: false
        }
    );
    world.set_theme(TextStyle::COLOR, Some(0xabcdef00)).unwrap();
    assert_eq!(
        world.resolve(label, TextStyle::COLOR).unwrap().value,
        0xabcdef00
    );
}
