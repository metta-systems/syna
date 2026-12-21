use {
    core::time::Duration,
    syna_core::{Attached, Label, Layout, LayoutStyle, Rect, Size, World},
    syna_layout_flex::{Axis, Flex, FlexItem},
};

#[test]
fn flex_respects_fixed_boundaries_but_item_edits_reach_parent() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let [row, left, right, label, other] = core::array::from_fn(|_| world.spawn());
    world
        .set(
            row,
            LayoutStyle::CONTAINER,
            Flex {
                axis: Axis::Row,
                ..Default::default()
            }
            .into(),
        )
        .unwrap();
    for (panel, child) in [(left, label), (right, other)] {
        world.attach(row, panel).unwrap();
        world.attach(panel, child).unwrap();
        layout.viewport(
            panel,
            Size {
                width: 80.,
                height: 30.,
            },
            0.,
        );
        world.insert(child, Label::new("x")).unwrap();
    }
    let frame = Rect {
        size: Size {
            width: 200.,
            height: 40.,
        },
        ..Default::default()
    };
    layout.update(&mut world, frame, Duration::ZERO).unwrap();
    let before = layout.geometry(other);
    world.set(label, Label::TEXT, "Changed".into()).unwrap();
    let stats = layout.update(&mut world, frame, Duration::ZERO).unwrap();
    assert_eq!(stats.arranged, 2);
    assert_eq!(layout.geometry(other), before);
    world
        .set(left, Attached::<FlexItem>::VALUE, FlexItem::fixed(100.))
        .unwrap();
    layout.update(&mut world, frame, Duration::ZERO).unwrap();
    assert_eq!(layout.geometry(right).unwrap().0.x, 100.);
    assert!(
        world
            .set(left, Attached::<FlexItem>::VALUE, FlexItem::fixed(f32::NAN))
            .is_err()
    );
}

#[test]
fn window_sizing_stops_at_fixed_viewports_and_ignores_resize() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let root = world.spawn();
    world
        .set(root, LayoutStyle::CONTAINER, Flex::default().into())
        .unwrap();
    let panel = world.spawn();
    let label = world.spawn();
    world.attach(root, panel).unwrap();
    world.attach(panel, label).unwrap();
    world.insert(label, Label::new("x")).unwrap();
    let fixed = Size {
        width: 80.,
        height: 24.,
    };
    layout.viewport(panel, fixed, 0.);
    let initial = layout.window_size(&world, root).unwrap();
    assert_eq!((initial.minimum, initial.preferred), (fixed, fixed));
    world
        .set(
            label,
            Label::TEXT,
            "A long label inside the fixed viewport".into(),
        )
        .unwrap();
    layout
        .update(&mut world, Rect::default(), Duration::ZERO)
        .unwrap();
    assert_eq!(layout.window_size(&world, root), Some(initial));
    layout.viewport(
        panel,
        Size {
            width: 140.,
            ..fixed
        },
        0.,
    );
    layout
        .update(&mut world, Rect::default(), Duration::ZERO)
        .unwrap();
    assert_eq!(
        layout.window_size(&world, root).unwrap().minimum.width,
        140.
    );
    world.despawn(root);
    assert_eq!(layout.window_size(&world, root), None);
}
