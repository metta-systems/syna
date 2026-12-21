use {
    core::time::Duration,
    syna::{layout::Measurement, prelude::*},
};

fn bounds(width: f32) -> Rect {
    Rect {
        size: Size {
            width,
            height: 100.,
        },
        ..Default::default()
    }
}

#[derive(Clone, Default, PartialEq)]
struct Indent(f32);

impl Placement for Indent {
    fn valid(&self) -> bool {
        self.0.is_finite() && self.0 >= 0.
    }
}

#[derive(PartialEq)]
struct Steps;

impl LayoutAlgorithm for Steps {
    type Item = Indent;

    fn arrange(
        &self,
        constraints: Constraints,
        items: &[Indent],
        measure: &mut dyn FnMut(usize, Constraints) -> Measurement,
    ) -> (Measurement, Vec<Rect>) {
        let mut size = Size::default();
        let slots = items
            .iter()
            .enumerate()
            .map(|(index, indent)| {
                let child = measure(
                    index,
                    Constraints::loose(Size {
                        width: (constraints.max().width - indent.0).max(0.),
                        height: f32::INFINITY,
                    }),
                )
                .size;
                let rect = Rect {
                    x: indent.0,
                    y: size.height,
                    size: child,
                };
                size.width = size.width.max(indent.0 + child.width);
                size.height += child.height;
                rect
            })
            .collect();
        (
            Measurement {
                size: constraints.constrain(size),
                baseline: None,
            },
            slots,
        )
    }
}

#[test]
fn external_algorithm_uses_validated_bound_property() {
    let mut ui = Ui::default();
    let root = ui.container(Steps);
    let child = root.label(&mut ui, "line").0;
    let property = Attached::<Indent>::VALUE;
    assert!(ui.world.set(child, property, Indent(-1.)).is_err());
    let signal = ui.world.signal(11.);
    ui.world
        .bind(child, property, move |context| {
            Ok(Indent(context.read(signal)?))
        })
        .unwrap();
    for indent in [11., 31.] {
        ui.world.set_signal(signal, indent).unwrap();
        ui.update(bounds(180.), Duration::ZERO).unwrap();
        assert_eq!(ui.layout.geometry(child).unwrap().0.x, indent);
        assert!(
            ui.layout
                .window_size(&ui.world, root.0)
                .unwrap()
                .preferred
                .width
                > indent
        );
    }
}

#[test]
fn dormant_cell_survives_reparent_and_matches_fresh_geometry() {
    fn setup(moved: bool) -> (Ui, Container, Container, Entity) {
        let mut ui = Ui::default();
        let grid = ui.container(Grid::new(
            [Track::Fixed(50.), Track::Fraction(1.)],
            [Track::Fraction(1.)],
        ));
        let column = grid.child(&mut ui, Flex::default());
        let panel = if moved { grid } else { column }.child(&mut ui, Flex::default());
        let label = panel.label(&mut ui, "Notes").0;
        (ui, grid, panel, label)
    }
    let (mut ui, grid, panel, label) = setup(false);
    ui.update(bounds(125.), Duration::ZERO).unwrap();
    let original = ui.layout.geometry(panel.0);
    let property = Attached::<GridPlacement>::VALUE;
    ui.world
        .set(panel.0, property, GridPlacement::cell(0, 1))
        .unwrap();
    let stats = ui.update(bounds(125.), Duration::ZERO).unwrap();
    assert_eq!(stats.arranged, 0);
    assert_eq!(ui.layout.geometry(panel.0), original);
    ui.world.reparent(panel.0, Some(grid.0), None).unwrap();
    ui.update(bounds(125.), Duration::ZERO).unwrap();
    assert_eq!(ui.layout.geometry(panel.0).unwrap().0.x, 50.);
    let (mut fresh, _, other, other_label) = setup(true);
    fresh
        .world
        .set(other.0, property, GridPlacement::cell(0, 1))
        .unwrap();
    for (app, child) in [(&mut ui, label), (&mut fresh, other_label)] {
        app.world.set(child, Label::TEXT, "Revised".into()).unwrap();
        app.update(bounds(200.), Duration::ZERO).unwrap();
        assert!(app.input().contains_point(child, [53., 3.]));
        assert_eq!(app.semantics(child).unwrap().name, "Revised");
    }
    assert_eq!(
        ui.layout.geometry(label),
        fresh.layout.geometry(other_label)
    );
    assert_eq!(ui.layout.geometry(panel.0), fresh.layout.geometry(other.0));
}

#[test]
fn spanning_grid_resolves_width_before_height_and_handles_overflow() {
    let mut grid = Grid::new(
        [Track::Fixed(20.), Track::Auto, Track::Fraction(1.)],
        [Track::Auto],
    );
    grid.gap = 5.;
    grid.padding = Insets::all(5.);
    let cells = [
        GridPlacement {
            column_span: 2,
            ..Default::default()
        },
        GridPlacement::cell(0, 2),
        GridPlacement::cell(0, usize::MAX),
    ];
    for (width, expected) in [(150., 75.), (50., 0.), (f32::INFINITY, 80.)] {
        let (metric, slots) = grid.arrange(
            Constraints::loose(Size {
                width,
                height: f32::INFINITY,
            }),
            &cells,
            &mut |index, limit| {
                assert!(index < 2);
                let width = if index == 0 { 60. } else { 80. };
                Measurement {
                    size: Size {
                        width,
                        height: if limit.max().width < width { 40. } else { 20. },
                    },
                    baseline: None,
                }
            },
        );
        assert_eq!(slots[0].size.width, 60.);
        assert_eq!(slots[1].x, 70.);
        assert_eq!(slots[1].size.width, expected);
        assert_eq!(slots[2].size, Size::default());
        assert_eq!(metric.size.height, if expected < 80. { 50. } else { 30. });
    }
}

#[test]
fn absolute_uses_local_edges_and_stack_clip() {
    let mut ui = Ui::default();
    let root = ui.container(Stack {
        padding: Insets::all(10.),
    });
    let base = root.child(&mut ui, Flex::default());
    let layer = root.child(&mut ui, Absolute::default());
    let control = layer.child(&mut ui, Flex::default());
    ui.world
        .set(
            control.0,
            Attached::<AbsolutePlacement>::VALUE,
            AbsolutePlacement {
                left: Some(-5.),
                right: Some(10.),
                bottom: Some(5.),
                height: Some(20.),
                ..Default::default()
            },
        )
        .unwrap();
    ui.update(bounds(200.), Duration::ZERO).unwrap();
    assert_eq!(ui.layout.geometry(base.0), ui.layout.geometry(layer.0));
    let (rect, clip) = ui.layout.geometry(control.0).unwrap();
    assert_eq!((rect.x, rect.y, rect.size.width), (5., 65., 175.));
    assert_eq!(clip.x, 10.);
    assert!(!ui.input().contains_point(control.0, [7., 70.]));
    assert!(ui.input().contains_point(control.0, [12., 70.]));
    assert_eq!(
        ui.layout.window_size(&ui.world, layer.0).unwrap().preferred,
        Size::default()
    );
}

#[test]
fn layouts_pass_known_dimensions_before_measuring_the_other_axis() {
    let frame = Constraints::tight(Size {
        width: 200.,
        height: 40.,
    });
    let mut measure = |_: usize, bounds: Constraints| {
        assert_eq!(bounds.min().height, 30.);
        assert_eq!(bounds.max().height, 30.);
        Measurement {
            size: bounds.constrain(Size {
                width: 2. * bounds.max().height,
                height: 30.,
            }),
            baseline: None,
        }
    };
    for rows in [
        vec![Track::Fixed(30.)],
        vec![Track::Fraction(3.), Track::Fraction(1.)],
    ] {
        let grid = Grid::new([Track::Auto], rows);
        let (_, slots) = grid.arrange(frame, &[GridPlacement::default()], &mut measure);
        assert_eq!(slots[0].size.width, 60.);
    }
    let (_, slots) = Absolute::default().arrange(
        frame,
        &[AbsolutePlacement {
            top: Some(4.),
            bottom: Some(6.),
            ..Default::default()
        }],
        &mut measure,
    );
    assert_eq!(slots[0].size.width, 60.);
    let (_, slots) = Stack {
        padding: Insets::all(5.),
    }
    .arrange(
        frame,
        &[StackPlacement {
            horizontal: Align::Center,
            ..Default::default()
        }],
        &mut measure,
    );
    assert_eq!(slots[0].x, 70.);
    assert_eq!(slots[0].size.width, 60.);
}
