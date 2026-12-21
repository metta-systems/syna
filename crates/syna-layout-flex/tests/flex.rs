use {
    syna_layout::{Constraints, Measurement, Size},
    syna_layout_flex::{Align, Axis, Flex, FlexItem, Insets, Justify},
};

fn size(width: f32, height: f32) -> Size {
    Size { width, height }
}

fn row() -> Flex {
    Flex {
        axis: Axis::Row,
        ..Default::default()
    }
}

#[test]
fn weights_redistribute_at_limits_and_preserve_fixed_sizes() {
    let mut small = FlexItem::weighted(1.);
    small.max.width = 15.;
    let items = [
        small,
        FlexItem::weighted(3.),
        FlexItem::weighted(1.),
        FlexItem::fixed(25.),
    ];
    let flex = Flex {
        padding: Insets::all(5.),
        gap: 2.,
        ..row()
    };
    let (_, slots) = flex.solve(Constraints::tight(size(156., 30.)), &items, |_, _| {
        Measurement::default()
    });
    assert_eq!(
        slots.iter().map(|slot| slot.size.width).collect::<Vec<_>>(),
        [15., 75., 25., 25.]
    );
    assert_eq!(slots[1].x, 22.);
    assert_eq!(slots[3].size.height, 20.);
    let mut flexible = FlexItem {
        basis: Some(50.),
        shrink: 3.,
        ..Default::default()
    };
    flexible.min.width = 40.;
    let other = FlexItem {
        basis: Some(50.),
        ..Default::default()
    };
    let (_, slots) = row().solve(
        Constraints::tight(size(60., 10.)),
        &[flexible, other],
        |_, _| Measurement::default(),
    );
    assert_eq!(slots[0].size.width, 40.);
    assert_eq!(slots[1].size.width, 20.);
}

#[test]
fn empty_unbounded_and_overflow_have_finite_slots() {
    let flex = Flex {
        gap: 5.,
        justify: Justify::Center,
        ..row()
    };
    let (natural, slots) = flex.solve(
        Constraints::tight(Size::default()),
        &[],
        |_, _| unreachable!(),
    );
    assert_eq!(natural.size, Size::default());
    assert!(slots.is_empty());
    let items = [FlexItem::weighted(1.), FlexItem::fixed(100.)];
    let measure = |_, _| Measurement {
        size: size(20., 10.),
        baseline: None,
    };
    let (natural, slots) = flex.solve(Constraints::default(), &items, measure);
    assert_eq!(natural.size, size(125., 10.));
    assert_eq!(slots[1].x, 25.);
    let (_, slots) = flex.solve(Constraints::tight(Size::default()), &items, measure);
    assert_eq!(slots[0].size, Size::default());
    assert_eq!(slots[1].size, size(100., 0.));
}

#[test]
fn allocated_width_updates_height_and_baseline() {
    let flex = Flex {
        align: Align::Baseline,
        ..row()
    };
    let (natural, slots) = flex.solve(
        Constraints::loose(size(60., 100.)),
        &[FlexItem::default(); 2],
        |index, bounds| {
            let height = if bounds.max().width < 60. { 40. } else { 20. };
            Measurement {
                size: size(60., height),
                baseline: Some([10., 16.][index]),
            }
        },
    );
    assert_eq!(natural.size.height, 46.);
    assert_eq!(slots[0].size, size(30., 40.));
    assert_eq!(slots[0].y + 10., slots[1].y + 16.);
    assert_eq!(natural.baseline, Some(16.));
}

#[test]
fn column_alignment_and_fractional_slots() {
    for (align, x) in [(Align::Start, 0.), (Align::Center, 40.), (Align::End, 80.)] {
        let flex = Flex {
            align,
            justify: Justify::End,
            ..Default::default()
        };
        let (_, slots) = flex.solve(
            Constraints::tight(size(100., 53.5)),
            &[FlexItem::fixed(20.)],
            |_, _| Measurement {
                size: size(20., 10.),
                baseline: None,
            },
        );
        assert_eq!((slots[0].x, slots[0].y), (x, 33.5));
    }
}

#[test]
fn explicit_row_basis_only_measures_at_final_width() {
    let mut widths = Vec::new();
    row().solve(
        Constraints::tight(size(120., 30.)),
        &[FlexItem::fixed(40.), FlexItem::weighted(1.)],
        |_, bounds| {
            widths.push(bounds.max().width);
            Measurement::default()
        },
    );
    assert_eq!(widths, [40., 80.]);
}

#[test]
fn client_minimum_accounts_for_shared_shrink_and_grow_weights() {
    use syna_layout::Intrinsic;
    let child = |width| {
        Intrinsic::leaf(Measurement {
            size: size(width, 20.),
            baseline: None,
        })
    };
    let flex = Flex {
        gap: 4.,
        padding: Insets::all(2.),
        ..row()
    };
    let item = FlexItem {
        basis: Some(100.),
        ..Default::default()
    };
    let sizes = flex.intrinsic(&[(item, child(70.)), (item, child(30.))]);
    assert_eq!(sizes.minimum.size, size(148., 24.));
    assert_eq!(sizes.preferred.size, size(208., 24.));
    let weights = flex.intrinsic(&[
        (FlexItem::weighted(1.), child(30.)),
        (FlexItem::weighted(2.), child(40.)),
    ]);
    assert_eq!(weights.minimum.size, size(98., 24.));
    let fixed = flex.intrinsic(&[
        (FlexItem::fixed(50.), child(20.)),
        (FlexItem::fixed(40.), child(30.)),
    ]);
    assert_eq!(fixed.minimum.size, size(98., 24.));
}

#[test]
fn fractional_padding_matches_the_precomputed_wrapping_width() {
    let available = size(510., 420.);
    let padding = Insets::all(available.width * 0.07);
    let expected = padding.inner(available).width;
    let flex = Flex {
        padding,
        ..Flex::default()
    };
    let (_, slots) = flex.solve(
        Constraints::tight(available),
        &[FlexItem::default()],
        |_, bounds| {
            assert_eq!(bounds.max().width, expected);
            Measurement::default()
        },
    );
    assert_eq!(slots[0].size.width, expected);
}
