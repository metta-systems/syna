use {
    core::time::Duration,
    syna_core::{Direction, Layout, LayoutStyle, World},
    syna_layout::{Constraints, LayoutAlgorithm, Measurement, Rect, Size},
    syna_layout_overflow::OverflowBar,
    syna_layout_wrap::{Axis, Justify, Wrap},
};

fn size(width: f32, height: f32) -> Size {
    Size { width, height }
}

#[derive(PartialEq)]
struct Button;

impl LayoutAlgorithm for Button {
    type Item = ();

    fn arrange(
        &self,
        bounds: Constraints,
        _: &[()],
        _: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        (
            Measurement {
                size: bounds.constrain(size(100., 30.)),
                baseline: None,
            },
            vec![],
        )
    }
}

#[test]
fn retained_children_reflow_and_mirror_without_reparenting() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let root = world.spawn();
    let buttons: [_; 3] = core::array::from_fn(|_| {
        let button = world.spawn();
        world
            .set(button, LayoutStyle::CONTAINER, Button.into())
            .unwrap();
        world.attach(root, button).unwrap();
        button
    });

    for (algorithm, rows, wide) in [
        (Wrap::default().into(), [0., 0., 30.], 0.),
        (OverflowBar::default().into(), [0., 30., 60.], 30.),
    ] {
        world.set(root, LayoutStyle::CONTAINER, algorithm).unwrap();
        for direction in [Direction::Ltr, Direction::Rtl] {
            world.set(root, LayoutStyle::DIRECTION, direction).unwrap();
            for width in [240., 300., 240.] {
                layout
                    .update(
                        &mut world,
                        Rect {
                            size: size(width, 90.),
                            ..Default::default()
                        },
                        Duration::ZERO,
                    )
                    .unwrap();
                let slots = buttons.map(|child| layout.allocated_slot(child).unwrap());
                assert_eq!(
                    slots.map(|slot| slot.y),
                    if width == 300. { [wide; 3] } else { rows }
                );
                let extent = layout.geometry(root).unwrap().0.size.width;
                assert_eq!(
                    slots[0].x,
                    if direction == Direction::Rtl {
                        extent - 100.
                    } else {
                        0.
                    }
                );
                assert!(slots.iter().all(|slot| slot.size == size(100., 30.)));
            }
        }
    }
}

#[test]
fn vertical_runs_align_on_both_axes_and_measure_once() {
    let wrap = Wrap {
        axis: Axis::Column,
        gap: 5.,
        run_gap: 10.,
        justify: Justify::End,
        align: Justify::Center,
        run_align: Justify::Center,
    };
    let mut calls = 0;
    let (_, slots) = wrap.arrange(
        Constraints::tight(size(90., 50.)),
        &[(); 3],
        &mut |index, bounds| {
            calls += 1;
            assert_eq!(bounds.min(), Size::default());
            Measurement {
                size: size([20., 10., 30.][index], 20.),
                baseline: None,
            }
        },
    );
    assert_eq!(calls, 3);
    assert_eq!(
        slots
            .iter()
            .map(|slot| (slot.x, slot.y))
            .collect::<Vec<_>>(),
        [(15., 5.), (20., 30.), (45., 30.)]
    );
}

#[test]
fn empty_and_unbounded_runs_have_finite_sizes() {
    for count in [0, 3] {
        let items = vec![(); count];
        let mut measure = |_: usize, _: Constraints| Measurement {
            size: size(100., 30.),
            baseline: None,
        };
        let expected = if count == 0 {
            Size::default()
        } else {
            size(300., 30.)
        };
        assert_eq!(
            Wrap::default()
                .arrange(Constraints::default(), &items, &mut measure)
                .0
                .size,
            expected
        );
        assert_eq!(
            OverflowBar::default()
                .arrange(Constraints::default(), &items, &mut measure)
                .0
                .size,
            expected
        );
    }
}
