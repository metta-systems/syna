use {
    core::time::Duration,
    syna_core::{Label, Layout, Node, Rect, Source, TextStyle, World},
    syna_inspect::{Formats, Graph},
};

#[test]
fn inspecting_effective_values_does_not_consume_or_commit() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let parent = world.spawn();
    let child = world.spawn();
    world.attach(parent, child).unwrap();
    world.insert(child, Label::new("secret")).unwrap();
    world.set_style(parent, TextStyle::SIZE, 24.).unwrap();
    world.set_theme(TextStyle::COLOR, Some(123)).unwrap();
    world.reset(child, TextStyle::COLOR).unwrap();
    let before = world.pending_property_changes().to_vec();
    let mut formats = Formats::default();
    let snapshot = formats.inspect(&world, &layout, child).unwrap();
    assert!(!format!("{snapshot:?}").contains("secret"));
    let size = snapshot
        .fields
        .iter()
        .find(|field| field.property == TextStyle::SIZE.id())
        .unwrap();
    assert_eq!(size.source, Some(Source::Styled(parent)));
    assert_eq!((size.local, size.value.as_str()), ("inherit", "24"));
    assert!(snapshot.fields.iter().any(|field| field.source
        == Some(Source::Reset {
            entity: child,
            themed: true
        })));
    formats.register::<String>(|_| "redacted".into());
    assert!(
        formats
            .inspect(&world, &layout, child)
            .unwrap()
            .fields
            .iter()
            .any(|field| field.value == "redacted")
    );
    assert_eq!(world.pending_property_changes(), before);
    layout.begin_trace();
    layout
        .update(&mut world, Rect::default(), Duration::ZERO)
        .unwrap();
    assert!(!layout.trace().unwrap().events.is_empty());
    layout.stop_trace();
    assert!(layout.trace().is_none());
    world.despawn(parent);
    assert!(formats.inspect(&world, &layout, child).is_none());
}

#[test]
fn conditional_edges_survive_failure_and_disappear_on_unmount() {
    let mut world = World::new();
    let entity = world.spawn();
    let branch = world.signal(0);
    let primary = world.signal(12.);
    let alternate = world.signal(18.);
    world
        .bind(entity, TextStyle::SIZE, move |context| {
            match context.read(branch)? {
                0 => context.read(primary),
                1 => context.read(alternate),
                _ => Err(context.fail("fixture")),
            }
        })
        .unwrap();
    let target = Node::External((entity, TextStyle::SIZE.id()));
    let formats = Formats::default();
    let before = world.binding_stats();
    assert!(
        formats
            .inspect(&world, &Layout::default(), entity)
            .unwrap()
            .fields
            .iter()
            .any(|field| field.bound)
    );
    assert_eq!(world.binding_stats(), before);
    world.commit().unwrap();
    let initial = Graph::capture(&world);
    assert!(initial.nodes[&target].inputs.contains(&primary.node()));
    world.set_signal(branch, 1).unwrap();
    world.commit().unwrap();
    let active = Graph::capture(&world);
    assert!(active.nodes[&primary.node()].subscribers.is_empty());
    assert!(
        active.nodes[&alternate.node()]
            .subscribers
            .contains(&target)
    );
    world.set_signal(branch, 2).unwrap();
    assert!(world.commit().is_err());
    assert_eq!(
        Graph::capture(&world).nodes[&target].inputs,
        active.nodes[&target].inputs
    );
    world.despawn(entity);
    world.spawn();
    assert_eq!(active.stale(&world), vec![target]);
    let after = Graph::capture(&world);
    assert!(after.stale(&world).is_empty());
    assert!(!after.nodes.contains_key(&target));
    assert!(after.nodes[&alternate.node()].subscribers.is_empty());
}

#[test]
fn bounded_history_correlates_late_damage_and_counts_overflow() {
    use {
        syna_extract::Extractor,
        syna_inspect::{Damage, History, Subject},
        syna_scene::Transaction,
    };
    let mut history = History::new(2);
    let mut layout = Layout::default();
    let mut world = World::new();
    layout
        .update(&mut world, Rect::default(), Duration::ZERO)
        .unwrap();
    for _ in 0..4100 {
        world.spawn();
    }
    layout.begin_trace();
    let stats = layout
        .update(&mut world, Rect::default(), Duration::ZERO)
        .unwrap();
    let extractor = Extractor::default();
    for epoch in 1..=3 {
        let delta = Transaction {
            base: Some(epoch - 1),
            epoch,
            ops: vec![],
        };
        history.capture(
            Subject::default(),
            &layout,
            &stats,
            &extractor,
            Some(&delta),
        );
    }
    assert!(history.frames()[0].dropped > 0);
    assert_eq!(history.frames().len(), 2);
    assert_eq!(history.dropped, 1);
    history.rendered(Damage::new(2, true, &[]));
    assert!(history.frames()[0].damage.is_none());
    assert_eq!(history.frames()[0].redraws, 1);
    history.rendered(Damage::new(2, false, &[Rect::default()]));
    assert_eq!(history.frames()[0].damage.unwrap().count, 1);
    assert!(history.frames()[1].damage.is_none());
}

#[test]
fn selected_paragraph_links_inherited_binding_and_width_to_actual_reflow() {
    use {
        std::sync::Arc,
        syna_inspect::{Diagnostics, identity, node_name},
    };
    let mut world = World::new();
    let mut layout = Layout::default();
    layout.set_text(
        syna_text::Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap(),
        1.,
    );
    let parent = world.spawn();
    let paragraph = world.spawn();
    let unrelated = world.spawn();
    world.attach(parent, paragraph).unwrap();
    world
        .insert(paragraph, Label::new("secret paragraph with several words"))
        .unwrap();
    let size = world.signal(12.);
    let scaled = world.computed(move |context| context.read(size));
    world
        .bind(parent, TextStyle::SIZE, move |context| context.read(scaled))
        .unwrap();
    let mut diagnostics = Diagnostics::new(2);
    let mut bounds = Rect::default();
    bounds.size.height = 500.;
    bounds.size.width = 300.;
    diagnostics.begin(&world, &mut layout);
    layout.update(&mut world, bounds, Duration::ZERO).unwrap();
    diagnostics.finish(&world, &layout, Some(1), "mount");
    diagnostics.begin(&world, &mut layout);
    world.set_signal(size, 24.).unwrap();
    layout.update(&mut world, bounds, Duration::ZERO).unwrap();
    diagnostics.finish(&world, &layout, Some(2), "zoom");
    let update = diagnostics.for_entity(paragraph).next_back().unwrap();
    let report = update.lines(paragraph).join("\n");
    assert!(
        report.contains(&format!("local {}", identity(parent))),
        "{report}"
    );
    assert!(
        report.contains(&node_name(size.node())) && report.contains(&node_name(scaled.node())),
        "{report}"
    );
    assert!(report.contains("lines 1 -> 2"), "{report}");
    assert!(!report.contains("secret"));
    assert!(update.lines(unrelated).is_empty());
    assert!(
        update
            .lines(parent)
            .join("\n")
            .contains("Measure from child")
    );
    diagnostics.begin(&world, &mut layout);
    bounds.size.width = 100.;
    layout.update(&mut world, bounds, Duration::ZERO).unwrap();
    diagnostics.finish(&world, &layout, Some(3), "resize");
    let report = diagnostics
        .for_entity(paragraph)
        .next_back()
        .unwrap()
        .lines(paragraph)
        .join("\n");
    assert!(
        report.contains("Root width 300.0 -> 100.0")
            && report.contains("Width 300.0 -> 100.0")
            && report.contains("width 0.0..100.0, height 0.0..500.0 px")
            && !report.contains("feeds"),
        "{report}"
    );
    assert_eq!(diagnostics.updates().len(), 2);
    assert_eq!(
        diagnostics.for_entity(unrelated).next().unwrap().epoch,
        Some(3)
    );
}

#[test]
fn audits_equal_output_switch_retained_edge_and_recycled_owner_without_paint() {
    use syna_inspect::{Diagnostics, Subscription::*};
    let mut world = World::new();
    let mut layout = Layout::default();
    let entity = world.spawn();
    let reader = Node::External((entity, TextStyle::SIZE.id()));
    let first = world.signal(12.);
    let second = world.signal(12.);
    let switch = world.signal(false);
    world
        .bind(entity, TextStyle::SIZE, move |context| {
            let signal = if context.read(switch)? { second } else { first };
            context.read(signal)
        })
        .unwrap();
    let mut diagnostics = Diagnostics::new(4);
    for step in 0..4 {
        diagnostics.begin(&world, &mut layout);
        match step {
            1 => {
                diagnostics.expect_release(first.node(), reader);
                world.set_signal(switch, true).unwrap();
            }
            2 => diagnostics.expect_release(second.node(), reader),
            3 => {
                world.despawn(entity);
                assert_ne!(world.spawn(), entity);
            }
            _ => {}
        }
        layout
            .update(&mut world, Rect::default(), Duration::ZERO)
            .unwrap();
        diagnostics.finish(&world, &layout, None, "update");
    }
    let updates = diagnostics.updates();
    assert!(
        updates[1]
            .subscriptions
            .contains(&Removed(first.node(), reader))
    );
    assert!(
        updates[1]
            .subscriptions
            .contains(&Added(second.node(), reader))
    );
    assert_eq!(updates[1].subscriptions.len(), 2);
    assert_eq!(updates[2].subscriptions, [Retained(second.node(), reader)]);
    assert!(
        updates[3]
            .subscriptions
            .contains(&Removed(second.node(), reader))
    );
    assert!(
        !updates[3]
            .subscriptions
            .iter()
            .any(|change| matches!(change, Stale(_)))
    );
    assert!(updates[3].lines(entity).join("\n").contains("Unmounted"));
}
