use {
    core::time::Duration,
    syna_core::{BindingError, Label, Layout, Node, Rect, Size, TextStyle, UpdateError, World},
};

fn bounds() -> Rect {
    Rect {
        size: Size {
            width: 320.,
            height: 48.,
        },
        ..Rect::default()
    }
}

#[test]
fn branch_switch_replaces_edges_even_when_text_is_equal() {
    let mut world = World::new();
    let label = world.spawn();
    let selector = world.signal(false);
    let summary = world.signal("S0");
    let detail = world.signal("D0");
    world
        .bind(label, Label::TEXT, move |context| {
            let branch = if context.read(selector)? {
                detail
            } else {
                summary
            };
            Ok(context.read(branch)?.into())
        })
        .unwrap();
    let mut layout = Layout::default();
    let target = Node::External((label, Label::TEXT.id()));
    for (step, expected, evaluations, shapes) in [
        (0, "S0", 1, 1),
        (1, "S0", 0, 0),
        (2, "D1", 1, 1),
        (3, "D1", 0, 0),
        (4, "D1", 1, 0),
        (5, "D1", 0, 0),
        (6, "S2", 1, 1),
    ] {
        match step {
            1 => world.set_signal(detail, "D1").unwrap(),
            2 => world.set_signal(selector, true).unwrap(),
            3 => world.set_signal(summary, "D1").unwrap(),
            4 => world.set_signal(selector, false).unwrap(),
            5 => world.set_signal(detail, "D2").unwrap(),
            6 => {
                world.set_signal(summary, "S1").unwrap();
                world.set_signal(summary, "S2").unwrap();
            }
            _ => {}
        }
        let frame = layout.update(&mut world, bounds(), Duration::ZERO).unwrap();
        assert_eq!(layout.label(label).unwrap().accessible_name, expected);
        assert_eq!(frame.passes[0], shapes);
        if shapes == 0 {
            assert_eq!(frame.passes, [0; 7]);
        }
        assert_eq!(world.binding_stats().evaluations, evaluations);
        assert_eq!(world.binding_stats().edges, 2);
        let (active, inactive) = if matches!(step, 2 | 3) {
            (detail, summary)
        } else {
            (summary, detail)
        };
        assert_eq!(
            world.binding_links(target).unwrap().inputs,
            [selector.node(), active.node()].into()
        );
        assert_eq!(
            world.binding_links(active.node()).unwrap().subscribers,
            [target].into()
        );
        assert!(
            world
                .binding_links(inactive.node())
                .unwrap()
                .subscribers
                .is_empty()
        );
    }
}

#[test]
fn diamond_publishes_one_consistent_revision_and_stops_at_equal_values() {
    let mut world = World::new();
    let source = world.signal(1_i32);
    let doubled = world.computed(move |context| Ok(context.read(source)?.abs() * 2));
    let tripled = world.computed(move |context| Ok(context.read(source)?.abs() * 3));
    let label = world.spawn();
    world
        .bind(label, Label::TEXT, move |context| {
            Ok((context.read(doubled)? + context.read(tripled)?).to_string())
        })
        .unwrap();
    for writes in [&[][..], &[2, 3], &[-3]] {
        for &value in writes {
            world.set_signal(source, value).unwrap()
        }
        world.commit().unwrap();
        let latest = writes.last().copied().unwrap_or(1).abs();
        assert_eq!(
            world.get::<Label>(label).unwrap().text(),
            (latest * 2 + latest * 3).to_string()
        );
        assert_eq!(
            world.drain_property_changes().count(),
            usize::from(writes != [-3])
        );
    }
    assert_eq!(world.binding_stats().evaluations, 2);
    assert_eq!(
        world
            .binding_links(Node::External((label, Label::TEXT.id())))
            .unwrap()
            .revision,
        2
    );
}

#[test]
fn failed_batch_preserves_outputs_until_corrected() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let label = world.spawn();
    let style = world.spawn();
    world.attach(style, label).unwrap();
    let count = world.signal(1);
    let size = world.signal(14.);
    world
        .bind(label, Label::TEXT, move |context| {
            Ok(context.read(count)?.to_string())
        })
        .unwrap();
    world
        .bind(style, TextStyle::SIZE, move |context| context.read(size))
        .unwrap();
    layout.update(&mut world, bounds(), Duration::ZERO).unwrap();
    world.set_signal(count, 2).unwrap();
    world.set_signal(size, -1.).unwrap();
    assert!(matches!(
        layout.update(&mut world, bounds(), Duration::ZERO),
        Err(UpdateError::Binding(BindingError::Invalid(_)))
    ));
    assert_eq!(world.get::<Label>(label).unwrap().text(), "1");
    assert_eq!(world.drain_property_changes().count(), 0);
    assert!(world.commit().is_err());
    assert_eq!(world.binding_stats().evaluations, 0);
    world.set_signal(size, 20.).unwrap();
    let frame = layout.update(&mut world, bounds(), Duration::ZERO).unwrap();
    assert_eq!(frame.passes[0], 1);
    assert_eq!(layout.label(label).unwrap().accessible_name, "2");
    assert_eq!(world.resolve(label, TextStyle::SIZE).unwrap().value, 20.);
}

#[test]
fn property_cycles_deletion_and_slot_reuse() {
    let mut world = World::new();
    let first = world.spawn();
    let second = world.spawn();
    world.set(second, Label::TEXT, "original".into()).unwrap();
    world
        .bind(first, Label::TEXT, move |context| {
            context.property(second, Label::TEXT)
        })
        .unwrap();
    world.commit().unwrap();
    world
        .bind(second, Label::TEXT, move |context| {
            context.property(first, Label::TEXT)
        })
        .unwrap();
    let key = |entity| Node::External((entity, Label::TEXT.id()));
    assert_eq!(
        world.commit(),
        Err(BindingError::Cycle(vec![
            key(second),
            key(first),
            key(second)
        ]))
    );
    world.set(second, Label::TEXT, "updated".into()).unwrap();
    world.commit().unwrap();
    world.remove::<Label>(second).unwrap();
    assert_eq!(
        world.commit(),
        Err(BindingError::Missing(vec![key(first), key(second)]))
    );
    assert_eq!(world.get::<Label>(first).unwrap().text(), "updated");
    world.insert(second, Label::new("restored")).unwrap();
    world.commit().unwrap();
    world.despawn(second);
    let replacement = world.spawn();
    world.insert(replacement, Label::new("unrelated")).unwrap();
    assert!(matches!(world.commit(), Err(BindingError::Missing(_))));
    assert!(world.binding_links(key(replacement)).is_none());
    assert_eq!(world.get::<Label>(first).unwrap().text(), "restored");
    world.despawn(first);
    world.commit().unwrap();
    assert_eq!(world.binding_stats().nodes, 0);
}

#[test]
fn inherited_staged_reads_and_local_replacement() {
    let mut world = World::new();
    let child = world.spawn();
    let parent = world.spawn();
    world.attach(parent, child).unwrap();
    let size = world.signal(16.);
    world
        .bind(child, Label::TEXT, move |context| {
            Ok(context.property(child, TextStyle::SIZE)?.to_string())
        })
        .unwrap();
    world
        .bind(parent, TextStyle::SIZE, move |context| context.read(size))
        .unwrap();
    world.commit().unwrap();
    assert_eq!(world.get::<Label>(child).unwrap().text(), "16");
    world.bind(child, TextStyle::SIZE, |_| Ok(22.)).unwrap();
    world.commit().unwrap();
    world.set(child, TextStyle::COLOR, 123).unwrap();
    world.set_signal(size, 18.).unwrap();
    world.commit().unwrap();
    assert_eq!(world.get::<Label>(child).unwrap().text(), "22");
    world.unbind(child, TextStyle::SIZE).unwrap();
    world.commit().unwrap();
    assert_eq!(world.get::<Label>(child).unwrap().text(), "18");
    world.set(child, Label::TEXT, "literal".into()).unwrap();
    world.remove_signal(size);
    assert!(matches!(world.commit(), Err(BindingError::Missing(_))));
    world.reset(parent, TextStyle::SIZE).unwrap();
    world.commit().unwrap();
    assert_eq!(world.get::<Label>(child).unwrap().text(), "literal");
}

#[test]
fn failed_branch_keeps_previous_subscriptions_and_retries_after_correction() {
    let mut world = World::new();
    let label = world.spawn();
    let selector = world.signal(false);
    let summary = world.signal("summary");
    let detail = world.signal("");
    world
        .bind(label, Label::TEXT, move |context| {
            let branch = if context.read(selector)? {
                detail
            } else {
                summary
            };
            let text = context.read(branch)?;
            if text.is_empty() {
                return Err(context.fail("empty text"));
            }
            Ok(text.to_owned())
        })
        .unwrap();
    world.commit().unwrap();
    let target = Node::External((label, Label::TEXT.id()));
    world.set_signal(selector, true).unwrap();
    assert_eq!(
        world.commit(),
        Err(BindingError::Failed(vec![target], "empty text".into()))
    );
    assert_eq!(
        world.binding_links(target).unwrap().inputs,
        [selector.node(), summary.node()].into()
    );
    assert_eq!(world.get::<Label>(label).unwrap().text(), "summary");
    world.set_signal(detail, "detail").unwrap();
    world.commit().unwrap();
    assert_eq!(world.get::<Label>(label).unwrap().text(), "detail");
    assert_eq!(
        world.binding_links(target).unwrap().inputs,
        [selector.node(), detail.node()].into()
    );
}

#[test]
fn editing_one_field_preserves_another_fields_binding() {
    let mut world = World::new();
    let label = world.spawn();
    let size = world.signal(16.);
    world
        .bind(label, TextStyle::SIZE, move |context| context.read(size))
        .unwrap();
    world.commit().unwrap();
    world
        .edit::<TextStyle>(label, |style| style.color = syna_core::Local::Value(123))
        .unwrap();
    world.set_signal(size, 20.).unwrap();
    world.commit().unwrap();
    assert_eq!(world.resolve(label, TextStyle::SIZE).unwrap().value, 20.);
    world
        .edit::<TextStyle>(label, |style| style.size = syna_core::Local::Value(17.))
        .unwrap();
    world.set_signal(size, 24.).unwrap();
    world.commit().unwrap();
    assert_eq!(world.resolve(label, TextStyle::SIZE).unwrap().value, 17.);
}

#[test]
fn fallback_cannot_publish_a_cycle() {
    let mut world = World::new();
    let label = world.spawn();
    world
        .bind(label, Label::TEXT, move |context| {
            Ok(context.property(label, Label::TEXT).unwrap_or_default())
        })
        .unwrap();
    assert!(matches!(world.commit(), Err(BindingError::Cycle(_))));
    assert_eq!(world.binding_stats().edges, 0);
    assert!(world.get::<Label>(label).is_none());
}
