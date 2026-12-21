use super::*;

#[test]
fn one_avatar_component_fits_flex_and_absolute_parents() {
    let mut ui = Ui::default();
    ui.layout.set_text(super::fonts(), 1.);
    let root = ui.row();
    let rail = root.child(&mut ui, Flex::default());
    let panel = root.child(&mut ui, Absolute::default());
    for parent in [rail, panel] {
        ui.world
            .set(parent.0, Attached::<FlexItem>::VALUE, FlexItem::fixed(100.))
            .unwrap();
    }
    let first = Avatar::mount(
        &mut ui,
        rail,
        "Mira",
        0xffb392ff,
        Duration::ZERO,
        Duration::ZERO,
    );
    let second = Avatar::mount(
        &mut ui,
        panel,
        "👩‍💻 Ada",
        0x72ddceff,
        Duration::from_secs(1),
        Duration::ZERO,
    );
    ui.world
        .set(
            first.root,
            Attached::<FlexItem>::VALUE,
            FlexItem::fixed(36.),
        )
        .unwrap();
    ui.world
        .set(
            second.root,
            Attached::<AbsolutePlacement>::VALUE,
            AbsolutePlacement {
                left: Some(12.),
                top: Some(8.),
                width: Some(36.),
                height: Some(36.),
                ..Default::default()
            },
        )
        .unwrap();
    let bounds = Rect {
        size: Size {
            width: 200.,
            height: 100.,
        },
        ..Default::default()
    };
    let mut frame = Frame::new(Duration::from_millis(180), false);
    first.update(&mut ui, &mut frame);
    second.update(&mut ui, &mut frame);
    ui.update_frame(bounds, frame).unwrap();
    assert_eq!(
        ui.world
            .resolve(first.root, PaintStyle::OFFSET)
            .unwrap()
            .value,
        [0., 12.]
    );
    assert_eq!(
        ui.world
            .resolve(second.root, PaintStyle::OFFSET)
            .unwrap()
            .value,
        [0., 0.]
    );
    let initial = ui.world.children(second.root).next().unwrap();
    assert_eq!(ui.semantics(initial).unwrap().name, "👩‍💻");
    let position = ui.layout.geometry(second.root).unwrap().0;
    assert_eq!((position.x, position.y), (112., 8.));
    ui.world.despawn(rail.0);
    let mut frame = Frame::new(Duration::from_millis(1180), false);
    second.update(&mut ui, &mut frame);
    ui.update_frame(bounds, frame).unwrap();
    assert!(!ui.world.contains(first.root));
    assert_eq!(
        ui.world
            .resolve(second.root, PaintStyle::OFFSET)
            .unwrap()
            .value,
        [0., 12.]
    );
}
