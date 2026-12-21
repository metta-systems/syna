use {
    core::time::Duration,
    syna_core::{LayoutStyle, Rect, Size},
    syna_widgets::{Attached, Axis, Flex, FlexItem, Ui},
};

#[test]
fn allocated_width_feeds_binding_before_publication_only_when_breakpoint_changes() {
    let mut ui = Ui::default();
    let root = ui.container(Flex {
        axis: Axis::Row,
        ..Default::default()
    });
    let container = root.child(&mut ui, Flex::default());
    let pane = container.0;
    let children: [_; 2] = core::array::from_fn(|_| {
        let child = container.child(&mut ui, Flex::default()).0;
        ui.world
            .set(child, Attached::<FlexItem>::VALUE, FlexItem::fixed(40.))
            .unwrap();
        child
    });
    let size = ui.observe_size(pane);
    assert_eq!(ui.world.signal_value(size), Some(&None));
    ui.world
        .bind(pane, LayoutStyle::CONTAINER, move |context| {
            let axis = if context.read(size)?.is_none_or(|size| size.width < 560.) {
                Axis::Column
            } else {
                Axis::Row
            };
            Ok(Flex {
                axis,
                ..Default::default()
            }
            .into())
        })
        .unwrap();

    let window = Rect {
        size: Size {
            width: 1000.,
            height: 500.,
        },
        ..Default::default()
    };
    for (length, passes) in [(600., 1), (600., 0), (590., 0), (559., 1), (560., 1)] {
        ui.world
            .set(pane, Attached::<FlexItem>::VALUE, FlexItem::fixed(length))
            .unwrap();
        let stats = ui.update(window, Duration::ZERO).unwrap();
        assert_eq!(ui.world.signal_value(size).unwrap().unwrap().width, length);
        assert_eq!(stats.component_passes, passes);
        let second = ui.layout.allocated_slot(children[1]).unwrap();
        assert_eq!(
            (second.x, second.y),
            if length < 560. { (0., 40.) } else { (40., 0.) }
        );
    }

    let again = ui.observe_size(pane);
    assert_eq!(size.node::<()>(), again.node::<()>());
    ui.world.despawn(pane);
    ui.update(window, Duration::ZERO).unwrap();
    assert!(ui.world.signal_value(size).is_none());
    assert!(ui.world.signal_value(again).is_none());
}
