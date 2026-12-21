use {
    super::*,
    syna::style::{NamedState, StateTransition},
};

fn panel(editing: bool) -> Sheet {
    let state = |name: &str, active, translate_y, opacity| NamedState {
        name: name.into(),
        active,
        rules: vec![(
            Selector::component("button"),
            Declarations {
                translate_y: Some(translate_y),
                opacity: Some(opacity),
                ..Default::default()
            },
        )],
    };
    let direction = |from: &str, to: &str, millis| {
        let timing = Some(Timing {
            easing: Easing::Linear,
            ..Timing::millis(millis)
        });
        StateTransition {
            from: from.into(),
            to: to.into(),
            offset: timing,
            opacity: timing,
            background: None,
        }
    };
    Sheet::default()
        .with_states(
            vec![
                state("preview", true, 0., 1.),
                state("editing", editing, 8., 0.5),
            ],
            vec![
                direction("*", "editing", 400),
                direction("preview", "editing", 200),
                direction("editing", "preview", 80),
            ],
        )
        .unwrap()
}

fn run(document: Option<Document>) {
    let (mut ui, parent, title, dirty) = setup();
    let preview = ui.world.signal(true);
    let mut registry = registry(title, dirty);
    registry.input("document.preview", Binding::Bool(preview));
    let registry = Arc::new(registry);
    let mut mounted = document.map(|source| registry.mount(&mut ui, parent, &source).unwrap());
    let button = mounted.as_ref().map_or_else(
        || parent.button(&mut ui, "Save").0,
        |screen| screen.export::<Button>("save").unwrap().entity,
    );
    let mut extractor = Extractor::default();
    let mut late = None;
    for (time, editing, reduced, expected) in [
        (0, false, false, 0.),
        (10, true, false, 0.),
        (110, true, false, 4.),
        (110, false, false, 4.),
        (150, false, false, 2.),
        (190, false, false, 0.),
        (200, true, true, 8.),
    ] {
        let now = Duration::from_millis(time);
        let stats = if let Some(screen) = mounted.as_mut() {
            ui.world.set_signal(dirty, editing).unwrap();
            let stats = screen
                .update_frame(&mut ui, bounds(), Frame::new(now, reduced))
                .unwrap();
            if editing {
                let entity = screen.export::<Button>("late").unwrap().entity;
                assert_eq!(
                    ui.world.resolve(entity, PaintStyle::OFFSET).unwrap().value,
                    [0., 8.]
                );
                late = Some(entity);
            } else if let Some(entity) = late.take() {
                assert!(!ui.world.contains(entity));
            }
            stats
        } else {
            ui.world
                .set_theme(Style::SHEET, Some(panel(editing)))
                .unwrap();
            ui.reduced_motion = reduced;
            ui.update(bounds(), now).unwrap()
        };
        extractor
            .extract_at(&ui.world, &ui.layout, &stats, now, reduced)
            .unwrap();
        let actual = ui
            .world
            .resolve(button, PaintStyle::OFFSET)
            .map_or(0., |value| value.value[1]);
        assert_eq!(actual, expected, "offset at {time}, editing={editing}");
        let group = extractor
            .id(button, syna::extract::VisualRole::Group)
            .unwrap();
        let scene = extractor.scene();
        let sample = scene.sample(now);
        let visual = sample
            .as_ref()
            .map_or(scene, |(scene, _)| scene)
            .visual(group)
            .unwrap();
        let syna::scene::Paint::Group(layer) = &visual.paint else {
            panic!()
        };
        assert_eq!(
            layer.opacity,
            1. - expected / 16.,
            "opacity at {time}, editing={editing}"
        );
        if reduced {
            assert_eq!(scene.motions().count(), 0);
        }
    }
    if let Some(screen) = mounted {
        screen.unmount(&mut ui);
        assert!(!ui.world.contains(button));
    }
}

#[test]
fn directional_states_in_rust() {
    run(None)
}

#[cfg(feature = "runtime")]
#[test]
fn directional_states_at_runtime() {
    run(Some(parse(include_str!("../../../ui/states.syna"))))
}

#[cfg(feature = "generated")]
#[test]
fn directional_states_generated() {
    run(Some(include!(concat!(env!("OUT_DIR"), "/states.rs"))))
}

#[cfg(feature = "runtime")]
#[test]
fn rejected_states_preserve_focus_bindings_and_the_active_scope() {
    let (mut ui, parent, title, dirty) = setup();
    let mut registry = registry(title, dirty);
    registry.input("document.preview", Binding::Bool(ui.world.signal(true)));
    let registry = Arc::new(registry);
    let source = include_str!("../../../ui/states.syna");
    let mut screen = registry.mount(&mut ui, parent, &parse(source)).unwrap();
    let update = |ui: &mut Ui, screen: &mut syna_declarative::Screen<Command<()>>| {
        screen
            .update_frame(ui, bounds(), Frame::new(Duration::ZERO, true))
            .unwrap();
    };
    update(&mut ui, &mut screen);
    let button = screen.export::<Button>("save").unwrap().entity;
    assert!(ui.change_focus(|input, world| input.focus_entity(world, button)));
    ui.world
        .bind(button, PaintStyle::GROUP_OPACITY, |_| Ok(0.7))
        .unwrap();
    ui.world.set_signal(dirty, true).unwrap();
    update(&mut ui, &mut screen);
    for invalid in [
        source.replace("name=\"editing\"", "name=\"preview\""),
        source.replace("document.dirty", "document.title"),
        source.replace("document.preview", "editing"),
        source.replace("to=\"editing\"", "to=\"missing\""),
        source.replace("translate-y=8", "width=8"),
        source.replace("animate offset", "animate size"),
    ] {
        assert!(
            screen.reconcile(&mut ui, &parse(&invalid)).is_err(),
            "{invalid}"
        );
        update(&mut ui, &mut screen);
        assert_eq!(screen.export::<Button>("save").unwrap().entity, button);
        assert!(ui.semantics(button).unwrap().focused);
        assert_eq!(
            ui.world.resolve(button, PaintStyle::OFFSET).unwrap().value,
            [0., 8.]
        );
        assert_eq!(
            ui.world
                .resolve(button, PaintStyle::GROUP_OPACITY)
                .unwrap()
                .value,
            0.7
        );
    }
    ui.world.clear(button, PaintStyle::GROUP_OPACITY).unwrap();
    update(&mut ui, &mut screen);
    assert_eq!(
        ui.world
            .resolve(button, PaintStyle::GROUP_OPACITY)
            .unwrap()
            .value,
        0.5
    );
    ui.world.set_signal(dirty, false).unwrap();
    update(&mut ui, &mut screen);
    assert_eq!(
        ui.world
            .resolve(button, PaintStyle::GROUP_OPACITY)
            .unwrap()
            .value,
        1.
    );
    assert!(ui.semantics(button).unwrap().focused);
}

#[test]
#[ignore = "release timing comparison"]
fn named_style_cost() {
    use std::time::Instant;
    let (mut ui, parent, _, _) = setup();
    ui.reduced_motion = true;
    let sheets = [panel(false), panel(true)];
    let buttons: Vec<_> = (0..100).map(|_| parent.button(&mut ui, "Save")).collect();
    ui.world
        .set_theme(Style::SHEET, Some(sheets[0].clone()))
        .unwrap();
    ui.update(bounds(), Duration::ZERO).unwrap();
    for changed in [0, 1, 100] {
        let mut times = Vec::new();
        for index in 0..220 {
            let start = Instant::now();
            let sheet = &sheets[(index + 1) % 2];
            if changed == 100 {
                ui.world
                    .set_theme(Style::SHEET, Some(sheet.clone()))
                    .unwrap();
            } else if changed == 1 {
                ui.world
                    .set(buttons[0].0, Style::SHEET, sheet.clone())
                    .unwrap();
            }
            ui.update(bounds(), Duration::ZERO).unwrap();
            if index >= 20 {
                times.push(start.elapsed());
            }
        }
        times.sort_unstable();
        println!(
            "named changed={changed} p50 {:?} p95 {:?} p99 {:?}",
            times[99], times[189], times[197]
        );
        if changed == 1 {
            ui.world.clear(buttons[0].0, Style::SHEET).unwrap();
        }
    }
}

#[test]
fn wildcard_transitions_apply_only_to_the_changing_property_and_yield_to_local_timing() {
    let (mut ui, parent, _, _) = setup();
    let button = parent.button(&mut ui, "Save");
    let sheet = |active| {
        Sheet::default()
            .with_states(
                vec![NamedState {
                    name: "alert".into(),
                    active,
                    rules: vec![(
                        Selector::component("button"),
                        Declarations {
                            background: Some(Color::Hover),
                            ..Default::default()
                        },
                    )],
                }],
                vec![StateTransition {
                    from: "*".into(),
                    to: "alert".into(),
                    background: Some(Timing::millis(320)),
                    offset: Some(Timing::millis(300)),
                    opacity: None,
                }],
            )
            .unwrap()
    };
    ui.world
        .set_theme(Style::SHEET, Some(sheet(false)))
        .unwrap();
    ui.update(bounds(), Duration::ZERO).unwrap();
    ui.world.set_theme(Style::SHEET, Some(sheet(true))).unwrap();
    let resolve = |ui: &Ui| Style::resolve(&ui.world, button.0, "button", State::default());
    assert_eq!(resolve(&ui).animate_background, Some(Timing::millis(320)));
    assert_eq!(resolve(&ui).animate_offset, None);
    ui.world
        .set(button.0, Style::LOCAL, Declarations::no_motion())
        .unwrap();
    assert_eq!(resolve(&ui).animate_background, Some(Timing::default()));
    ui.update(bounds(), Duration::ZERO).unwrap();
    assert_eq!(background(&ui, button), Colors::LIGHT.hover);
    ui.world.clear(button.0, Style::LOCAL).unwrap();
    assert_eq!(resolve(&ui).animate_background, None);
    ui.world.set_theme(Style::SHEET, None).unwrap();
    ui.reduced_motion = true;
    ui.update(bounds(), Duration::ZERO).unwrap();
    assert_eq!(background(&ui, button), Colors::LIGHT.control);
}
