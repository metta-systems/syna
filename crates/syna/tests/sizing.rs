use {
    core::time::Duration,
    syna::{
        core::ParagraphLocale, extract::Extractor, layout::Measurement, paint::Affine, prelude::*,
    },
};

fn size(width: f32, height: f32) -> Size {
    Size { width, height }
}

fn area(width: f32, height: f32) -> Rect {
    Rect {
        size: size(width, height),
        ..Default::default()
    }
}

#[test]
fn ratios_and_fractions_respect_limits_and_handle_unbounded_axes() {
    let ratio = AspectRatio(16. / 9.);
    for (limits, expected) in [
        (Constraints::loose(size(320., 240.)), size(320., 180.)),
        (Constraints::tight(size(320., 240.)), size(320., 240.)),
        (Constraints::loose(size(0., 240.)), Size::default()),
        (
            Constraints::loose(size(f32::INFINITY, 180.)),
            size(320., 180.),
        ),
        (
            Constraints::loose(size(320., f32::INFINITY)),
            size(320., 180.),
        ),
        (Constraints::default(), size(160., 90.)),
        (
            Constraints::new(size(0., 200.), size(320., 240.)),
            size(320., 200.),
        ),
    ] {
        let (_, slots) = ratio.arrange(limits, &[()], &mut |_, bounds| Measurement {
            size: bounds.constrain(size(160., 20.)),
            baseline: None,
        });
        assert_eq!(slots[0].size, expected);
    }
    let fraction = FractionallySizedBox {
        width: Some(0.5),
        height: Some(1.5),
    };
    let (_, slots) = fraction.arrange(Constraints::tight(size(100., 40.)), &[()], &mut |_, _| {
        Measurement::default()
    });
    assert_eq!(
        slots[0],
        Rect {
            x: 25.,
            y: -10.,
            size: size(50., 60.)
        }
    );
    assert_eq!(
        fraction.child_bounds(Constraints::default()),
        Constraints::default()
    );
    assert!(!AspectRatio(0.).valid());
    assert!(
        !FractionallySizedBox {
            width: Some(f32::NAN),
            height: None
        }
        .valid()
    );
}

#[test]
fn fit_modes_scale_without_changing_the_source_canvas() {
    let source = size(640., 360.);
    let target = size(320., 240.);
    for (mode, expected) in [
        (BoxFit::Contain, size(320., 180.)),
        (BoxFit::Cover, size(426.66666, 240.)),
        (BoxFit::Fill, target),
        (BoxFit::FitWidth, size(320., 180.)),
        (BoxFit::FitHeight, size(426.66666, 240.)),
        (BoxFit::None, source),
        (BoxFit::ScaleDown, size(320., 180.)),
    ] {
        let fitted = area(640., 360.).transformed(mode.transform(source, target));
        assert!(
            (fitted.size.width - expected.width).abs() < 0.001
                && (fitted.size.height - expected.height).abs() < 0.001
        );
        assert!(mode.transform(Size::default(), target).is_finite());
    }
    assert_eq!(
        area(320., 240.)
            .transformed(BoxFit::ScaleDown.transform(target, source))
            .size,
        target
    );
}

#[test]
fn fit_changes_pixels_input_and_accessible_clip_together() {
    let mut ui = Ui::default();
    let mut extractor = Extractor::default();
    let fit = |mode| FittedBox::new(mode).source(size(640., 360.));
    let frame = ui.container(fit(BoxFit::Contain));
    let content = frame.child(&mut ui, Stack::default());
    let child = content.child(&mut ui, Stack::default()).0;
    ui.world
        .insert(child, syna::input::Interactive::default())
        .unwrap();
    ui.world
        .set(
            child,
            PaintStyle::BACKGROUND,
            Background {
                bounds: None,
                color: 0xff0022ff,
            },
        )
        .unwrap();
    let window = area(320., 240.);
    for mode in [BoxFit::Contain, BoxFit::Cover, BoxFit::Contain] {
        ui.world
            .set(frame.0, LayoutStyle::CONTAINER, fit(mode).into())
            .unwrap();
        let stats = ui.update(window, Duration::ZERO).unwrap();
        assert_eq!(
            ui.layout.allocated_slot(child).unwrap().size,
            size(640., 360.)
        );
        let placement = ui.input().placement(child).unwrap();
        let center = placement.local([160., 120.]).unwrap();
        assert_eq!(center, [320., 180.]);
        let cover = mode == BoxFit::Cover;
        assert_eq!(ui.input().contains_point(child, [5., 5.]), cover);
        assert!(!ui.input().contains_point(child, [-1., 120.]));
        let visible = ui.accessible_bounds(child).unwrap();
        assert_eq!(
            visible,
            if cover {
                window
            } else {
                Rect {
                    y: 30.,
                    ..area(320., 180.)
                }
            }
        );
        extractor.extract(&ui.world, &ui.layout, &stats).unwrap();
        let image = syna_render::cpu_frame(extractor.scene(), 340, 260);
        let red = |x: usize, y: usize| {
            image.data_as_u8_slice()[(y * 340 + x) * 4..][..4] == [255, 0, 34, 255]
        };
        assert!(red(160, 120));
        assert_eq!(red(5, 5), cover);
        assert!(!red(325, 120));
    }
    ui.world
        .set(
            content.0,
            PaintStyle::TRANSFORM,
            Affine::translate((20., 0.)),
        )
        .unwrap();
    ui.update(window, Duration::ZERO).unwrap();
    assert_eq!(
        ui.input().placement(child).unwrap().local([160., 120.]),
        Some([300., 180.])
    );
}

fn text_tree(depth: usize, font: f32, locale: &str) -> (Ui, Entity, Entity) {
    let mut ui = Ui::default();
    ui.layout.set_text(
        syna::text::Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
        1.,
    );
    let root = ui.container(IntrinsicHeight);
    let mut parent = root;
    for _ in 0..depth {
        parent = parent
            .child(&mut ui, IntrinsicWidth)
            .child(&mut ui, IntrinsicHeight);
    }
    let label = parent
        .label(&mut ui, "one two three four five six seven eight")
        .0;
    ui.world.set(label, TextStyle::SIZE, font).unwrap();
    ui.world
        .set(label, Label::LOCALE, ParagraphLocale::new(locale, false))
        .unwrap();
    ui.update(area(120., 300.), Duration::ZERO).unwrap();
    (ui, root.0, label)
}

#[test]
fn nested_intrinsics_cache_cross_axis_requests_and_invalidate_on_font_and_locale() {
    use IntrinsicQuery::*;
    let (mut ui, root, label) = text_tree(8, 16., "en");
    let requests = [
        MinWidth(80.),
        MaxWidth(80.),
        MinHeight(100.),
        MaxHeight(100.),
        MaxHeight(500.),
    ];
    let read = |ui: &mut Ui, entity| {
        requests.map(|query| {
            ui.layout
                .intrinsic_extent(&ui.world, entity, query)
                .unwrap()
        })
    };
    let initial = read(&mut ui, root);
    assert!(initial[0] < initial[1]);
    assert!(initial[2] > initial[4]);
    let cold = ui.layout.query_stats();
    assert_eq!(read(&mut ui, root), initial);
    let warm = ui.layout.query_stats();
    assert_eq!(warm.misses, cold.misses);
    assert_eq!(warm.hits - cold.hits, requests.len());
    assert_eq!(cold.misses, 18 * requests.len());
    for (font, language) in [(22., "en"), (22., "es")] {
        ui.world.set(label, TextStyle::SIZE, font).unwrap();
        ui.world
            .set(label, Label::LOCALE, ParagraphLocale::new(language, false))
            .unwrap();
        ui.update(area(120., 300.), Duration::ZERO).unwrap();
        let before = ui.layout.query_stats().misses;
        let result = read(&mut ui, root);
        assert!(ui.layout.query_stats().misses > before);
        let (mut fresh, other, _) = text_tree(8, font, language);
        assert_eq!(result, read(&mut fresh, other));
        assert!(result[1] > initial[1]);
    }
}

#[test]
fn intrinsic_wrappers_size_a_wrapped_row_and_a_natural_caption() {
    let mut ui = Ui::default();
    ui.layout.set_text(
        syna::text::Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
        1.,
    );
    let root = ui.container(Stack::default());
    let height = root.child(&mut ui, IntrinsicHeight);
    let caption = root.child(&mut ui, IntrinsicWidth);
    for (wrapper, horizontal) in [(height, Align::Stretch), (caption, Align::Start)] {
        ui.world
            .set(
                wrapper.0,
                Attached::<StackPlacement>::VALUE,
                StackPlacement {
                    horizontal,
                    vertical: Align::Start,
                },
            )
            .unwrap();
    }
    let title = caption.label(&mut ui, "Title").0;
    let row = height.child(
        &mut ui,
        Flex {
            axis: Axis::Row,
            align: Align::Stretch,
            ..Default::default()
        },
    );
    let short = row.label(&mut ui, "Short").0;
    let long = row
        .label(&mut ui, "one two three four five six seven eight")
        .0;
    for label in [short, long] {
        ui.world
            .set(label, Attached::<FlexItem>::VALUE, FlexItem::weighted(1.))
            .unwrap();
    }
    for width in [160., 320.] {
        ui.update(area(width, 400.), Duration::ZERO).unwrap();
        let wrapped = ui
            .layout
            .intrinsic_extent(&ui.world, long, IntrinsicQuery::MaxHeight(width / 2.))
            .unwrap();
        let natural = ui
            .layout
            .intrinsic_extent(&ui.world, title, IntrinsicQuery::MaxWidth(400.))
            .unwrap();
        assert_eq!(
            ui.layout.allocated_slot(caption.0).unwrap().size.width,
            natural
        );
        assert!(wrapped > ui.layout.allocated_slot(title).unwrap().size.height);
        for label in [short, long] {
            assert_eq!(
                ui.layout.allocated_slot(label).unwrap().size,
                size(width / 2., wrapped)
            );
        }
    }
}

#[test]
#[ignore = "CPU sampling, run in release mode"]
fn profile_nested_intrinsics() {
    use std::time::Instant;

    let (mut ui, root, _) = text_tree(8, 16., "en");
    let mut cold = Vec::new();
    let mut warm = Vec::new();
    for index in 0..512 {
        let request = IntrinsicQuery::MaxHeight(80. + index as f32 * 0.25);
        for samples in [&mut cold, &mut warm] {
            let start = Instant::now();
            let height = ui
                .layout
                .intrinsic_extent(&ui.world, root, request)
                .unwrap();
            samples.push(start.elapsed());
            assert!(height > 0.);
        }
    }
    for (name, mut samples) in [("distinct widths", cold), ("cached", warm)] {
        samples.sort_unstable();
        println!("{name} p50 {:?} p95 {:?}", samples[256], samples[486]);
    }
}

#[test]
fn flow_updates_hit_and_accessible_geometry_without_layout() {
    let mut ui = Ui::default();
    let owner = ui.container(Absolute::default());
    let target = owner.child(&mut ui, Stack::default()).0;
    ui.world
        .insert(target, syna::input::Interactive::default())
        .unwrap();
    ui.world
        .set(
            target,
            Attached::<AbsolutePlacement>::VALUE,
            AbsolutePlacement {
                left: Some(0.),
                top: Some(0.),
                width: Some(60.),
                height: Some(80.),
                ..Default::default()
            },
        )
        .unwrap();
    let frame = area(200., 80.);
    ui.update(frame, Duration::ZERO).unwrap();
    ui.set_flow(
        owner.0,
        Flow::new(
            1.,
            syna::animation::Timing::millis(180),
            |progress, _, parent, slot| {
                assert_eq!(slot.size.height, parent.height);
                Affine::translate((f64::from(progress * parent.width / 2.), 0.))
            },
        ),
    );
    for millis in [0, 90, 180] {
        let stats = ui.update(frame, Duration::from_millis(millis)).unwrap();
        assert_eq!((stats.measured, stats.arranged), (0, 0));
        assert_eq!(stats.next_deadline.is_some(), millis < 180);
        let placement = ui.input().placement(target).unwrap();
        let bounds = ui.accessible_bounds(target).unwrap();
        assert_eq!(bounds.x, placement.bounds.x);
        assert!(ui.input().contains_point(target, [bounds.x + 10., 10.]));
        assert_eq!(ui.input().contains_point(target, [10., 10.]), millis == 0);
        if millis == 180 {
            assert_eq!(bounds.x, 100.);
        }
    }
    let other = ui.container(Stack::default());
    ui.world.reparent(target, Some(other.0), None).unwrap();
    ui.update(frame, Duration::from_millis(200)).unwrap();
    assert!(ui.world.resolve(target, PaintStyle::TRANSFORM).is_none());
}
