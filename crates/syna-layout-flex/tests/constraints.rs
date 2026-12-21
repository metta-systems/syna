use {
    core::time::Duration,
    syna_core::{Attached, Layout, LayoutStyle, World},
    syna_layout::{Constraints, LayoutAlgorithm, MeasureCache, Measurement, Rect, Size},
    syna_layout_flex::{Axis, Flex, FlexItem},
};

fn size(width: f32, height: f32) -> Size {
    Size { width, height }
}

// A 120 × 60 image scales down proportionally before its sibling takes the rest.
fn thumbnail(bounds: Constraints) -> Measurement {
    let limit = bounds.constrain(size(120., 60.));
    let width = limit.width.min(2. * limit.height);
    Measurement {
        size: bounds.constrain(size(width, width / 2.)),
        baseline: None,
    }
}

#[derive(PartialEq)]
struct Thumbnail;

impl LayoutAlgorithm for Thumbnail {
    type Item = ();

    fn arrange(
        &self,
        constraints: Constraints,
        _: &[()],
        _: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        (thumbnail(constraints), vec![])
    }
}

#[test]
fn row_height_changes_the_width_reserved_for_a_thumbnail() {
    let row = Flex {
        axis: Axis::Row,
        ..Default::default()
    };
    let mut world = World::new();
    let mut layout = Layout::default();
    let [root, image, sibling] = core::array::from_fn(|_| world.spawn());
    world.set(root, LayoutStyle::CONTAINER, row.into()).unwrap();
    world
        .set(image, LayoutStyle::CONTAINER, Thumbnail.into())
        .unwrap();
    world
        .set(sibling, Attached::<FlexItem>::VALUE, FlexItem::weighted(1.))
        .unwrap();
    world.attach(root, image).unwrap();
    world.attach(root, sibling).unwrap();

    for (height, expected) in [(60., 120.), (30., 60.), (60., 120.)] {
        let available = size(300., height);
        layout
            .update(
                &mut world,
                Rect {
                    size: available,
                    ..Default::default()
                },
                Duration::ZERO,
            )
            .unwrap();
        let actual = layout.allocated_slot(sibling).unwrap().x;

        assert_eq!(actual, expected);
        assert_eq!(
            layout.allocated_slot(sibling).unwrap().size.width,
            300. - expected
        );
    }
}

#[test]
fn preferred_size_depends_on_both_height_bounds_even_at_identical_width() {
    let mut cache = MeasureCache::default();
    let mut computations = 0;
    for (minimum, maximum, expected) in [
        (0., f32::INFINITY, 60.),
        (0., 30., 30.),
        (0., f32::INFINITY, 60.),
        (80., f32::INFINITY, 80.),
        (80., f32::INFINITY, 80.),
    ] {
        let bounds = Constraints::new(size(0., minimum), size(120., maximum));
        let result = cache.measure(bounds, 1, || {
            computations += 1;
            thumbnail(bounds)
        });
        assert_eq!(result.size.height, expected);
    }
    assert_eq!(computations, 3);
}

#[test]
fn nested_row_in_a_scrolling_column_gets_natural_then_allocated_height() {
    let column = Flex::default();
    let row = Flex {
        axis: Axis::Row,
        ..Default::default()
    };
    let scroll = Constraints::loose(size(200., f32::INFINITY)).tighten(Some(200.), None);
    let mut measurements = vec![];
    let (content, slots) = column.solve(scroll, &[FlexItem::weighted(1.)], |_, bounds| {
        measurements.push(bounds);
        row.solve(bounds, &[FlexItem::weighted(1.)], |_, child| {
            thumbnail(child)
        })
        .0
    });
    assert_eq!(content.size, size(200., 60.));
    assert_eq!(slots[0].size, content.size);
    assert_eq!(measurements, [scroll, Constraints::tight(content.size)]);
}

#[test]
fn a_loose_maximum_does_not_expand_a_natural_size_control() {
    let bounds = Constraints::loose(size(800., 240.));
    let item = FlexItem {
        grow: 1.,
        ..Default::default()
    };
    let (metric, slots) = Flex::default().solve(bounds, &[item], |_, child| thumbnail(child));
    assert_eq!(metric.size, size(120., 60.));
    assert_eq!(slots[0].size, metric.size);
}

#[test]
fn preferred_cache_distinguishes_minima_and_reuses_repeated_probes() {
    #[derive(PartialEq)]
    struct Probe;

    impl LayoutAlgorithm for Probe {
        type Item = ();

        fn arrange(
            &self,
            bounds: Constraints,
            _: &[()],
            measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
        ) -> (Measurement, Vec<Rect>) {
            let maximum = size(200., 100.);
            let loose = Constraints::loose(maximum);
            let raised = Constraints::new(size(0., 80.), maximum);
            assert_eq!(measure(0, loose).size, size(120., 60.));
            assert_eq!(measure(0, raised).size, size(120., 80.));
            assert_eq!(measure(0, loose).size, size(120., 60.));
            let slot = Rect {
                size: size(120., 60.),
                ..Default::default()
            };
            (
                Measurement {
                    size: bounds.max(),
                    baseline: None,
                },
                vec![slot],
            )
        }
    }

    let mut world = World::new();
    let mut layout = Layout::default();
    let root = world.spawn();
    let image = world.spawn();
    world
        .set(root, LayoutStyle::CONTAINER, Probe.into())
        .unwrap();
    world
        .set(image, LayoutStyle::CONTAINER, Thumbnail.into())
        .unwrap();
    world.attach(root, image).unwrap();
    let frame = Rect {
        size: size(300., 100.),
        ..Default::default()
    };
    let stats = layout.update(&mut world, frame, Duration::ZERO).unwrap();
    assert_eq!(stats.cache_hits, 1);
}
