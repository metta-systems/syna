use {
    super::*,
    syna::{
        input::{Button as PointerButton, Event, Input, PointerChange},
        style::{Color, Declarations, Easing, Selector, Sheet, State, Style, Timing},
    },
};

fn pointer(change: PointerChange) -> Event {
    Event {
        input: Input::Pointer {
            kind: Default::default(),
            id: 0,
            position: [16., 12.],
            change,
        },
        modifiers: Default::default(),
        at: Duration::ZERO,
    }
}

fn background(ui: &Ui, button: Button) -> u32 {
    let face = ui.world.children(button.0).next().unwrap();
    ui.world
        .resolve(face, PaintStyle::BACKGROUND)
        .unwrap()
        .value
        .color
}

fn install(ui: &mut Ui, values: Declarations) {
    ui.world
        .set_theme(
            Style::SHEET,
            Some(Sheet::new(vec![(Selector::component("button"), values)])),
        )
        .unwrap();
}

#[test]
fn theme_reaches_unmarked_late_buttons_and_respects_bound_properties() {
    let (mut ui, parent, _, _) = setup();
    ui.reduced_motion = true;
    let first = parent.button(&mut ui, "Save");
    ui.update(bounds(), Duration::ZERO).unwrap();
    let mut values = Declarations {
        background: Some(Color::Surface),
        color: Some(Color::Text),
        ..Default::default()
    };
    install(&mut ui, values);
    assert_eq!(ui.update(bounds(), Duration::ZERO).unwrap().measured, 0);
    assert_eq!(background(&ui, first), Colors::LIGHT.surface);
    let late = parent.button(&mut ui, "Discard");
    let label = late.label(&ui).unwrap().0;
    ui.world.bind(label, TextStyle::COLOR, |_| Ok(123)).unwrap();
    ui.update(bounds(), Duration::ZERO).unwrap();
    assert_eq!(background(&ui, late), Colors::LIGHT.surface);
    Colors::DARK.apply(&mut ui.world).unwrap();
    assert_eq!(ui.update(bounds(), Duration::ZERO).unwrap().measured, 0);
    assert_eq!(background(&ui, late), Colors::DARK.surface);
    assert_eq!(
        ui.world.resolve(label, TextStyle::COLOR).unwrap().value,
        123
    );
    ui.world.clear(label, TextStyle::COLOR).unwrap();
    values.font_size = Some(26.);
    install(&mut ui, values);
    assert!(ui.update(bounds(), Duration::ZERO).unwrap().measured > 0);
    assert_eq!(ui.world.resolve(label, TextStyle::SIZE).unwrap().value, 26.);
    assert_eq!(
        ui.world.resolve(label, TextStyle::COLOR).unwrap().value,
        Colors::DARK.text
    );
    ui.world.set_theme(Style::SHEET, None).unwrap();
    ui.update(bounds(), Duration::ZERO).unwrap();
    assert_eq!(background(&ui, late), Colors::DARK.control);
    assert_ne!(ui.world.resolve(label, TextStyle::SIZE).unwrap().value, 26.);
}

#[test]
fn a_single_motion_rule_controls_press_and_stops_in_flight() {
    let (mut ui, parent, _, _) = setup();
    let save = parent.button(&mut ui, "Save");
    let timing = Timing {
        easing: Easing::Linear,
        ..Timing::millis(200)
    };
    install(
        &mut ui,
        Declarations {
            animate_offset: Some(timing),
            animate_background: Some(timing),
            ..Default::default()
        },
    );
    ui.update(bounds(), Duration::ZERO).unwrap();
    ui.dispatch(&pointer(PointerChange::Down(PointerButton::Primary)));
    let update = |ui: &mut Ui, time| ui.update(bounds(), Duration::from_millis(time)).unwrap();
    assert!(update(&mut ui, 10).next_deadline.is_some());
    update(&mut ui, 60);
    assert_eq!(
        ui.world.resolve(save.0, PaintStyle::OFFSET).unwrap().value,
        [0., 0.5]
    );
    install(&mut ui, Declarations::no_motion());
    assert_eq!(update(&mut ui, 61).next_deadline, None);
    assert_eq!(
        ui.world.resolve(save.0, PaintStyle::OFFSET).unwrap().value,
        [0., 2.]
    );
    assert_eq!(background(&ui, save), Colors::LIGHT.pressed);
    assert_eq!(
        ui.world
            .resolve(save.0, PaintStyle::BACKGROUND)
            .unwrap()
            .value
            .color,
        Colors::LIGHT.focus
    );
    ui.world.set(save.0, PaintStyle::OFFSET, [4., 5.]).unwrap();
    ui.dispatch(&pointer(PointerChange::Cancel));
    update(&mut ui, 70);
    assert_eq!(
        ui.world.resolve(save.0, PaintStyle::OFFSET).unwrap().value,
        [4., 5.]
    );
}

#[cfg(feature = "scss")]
#[test]
fn sass_and_rust_agree_and_invalid_edits_leave_live_style_intact() {
    let sheet = syna::css::scss("toolbar.scss", include_str!("../../ui/toolbar.scss")).unwrap();
    let (mut ui, parent, _, _) = setup();
    ui.world.set_theme(Style::SHEET, Some(sheet)).unwrap();
    let button = parent.button(&mut ui, "Save");
    let style = Style::resolve(&ui.world, button.0, "button", State::default());
    assert_eq!(
        style.animate_background,
        Some(Timing {
            easing: Easing::Linear,
            ..Timing::millis(160)
        })
    );
    let mut extractor = Extractor::default();
    let update = |ui: &mut Ui, extractor: &mut Extractor, time, reduced| {
        let now = Duration::from_millis(time);
        ui.reduced_motion = reduced;
        let stats = ui.update(bounds(), now).unwrap();
        extractor
            .extract_at(&ui.world, &ui.layout, &stats, now, reduced)
            .unwrap();
    };
    update(&mut ui, &mut extractor, 0, false);
    ui.world.set(button.0, ButtonStyle::ENABLED, false).unwrap();
    update(&mut ui, &mut extractor, 10, false);
    assert_eq!(extractor.scene().motions().count(), 1);
    assert!(syna::css::scss("toolbar.scss", "button { font-size: 4em }").is_err());
    assert_eq!(
        Style::resolve(&ui.world, button.0, "button", State::default()),
        style
    );
    update(&mut ui, &mut extractor, 30, true);
    assert_eq!(extractor.scene().motions().count(), 0);
    ui.world.despawn(button.0);
    update(&mut ui, &mut extractor, 40, false);
    assert_eq!(extractor.scene().motions().count(), 0);
}

#[test]
#[ignore = "release timing comparison"]
fn style_cost() {
    use std::time::Instant;
    for styled in [false, true] {
        let (mut ui, parent, _, _) = setup();
        ui.reduced_motion = true;
        if styled {
            let rules = (0..16)
                .map(|index| {
                    (
                        Selector {
                            component: Some("button".into()),
                            class: Some(format!("kind{index}").into()),
                            state: State::default(),
                        },
                        Declarations {
                            background: Some(Color::Hover),
                            ..Default::default()
                        },
                    )
                })
                .collect();
            ui.world
                .set_theme(Style::SHEET, Some(Sheet::new(rules)))
                .unwrap();
        }
        let buttons: Vec<_> = (0..100)
            .map(|_| {
                let button = parent.button(&mut ui, "Save");
                ui.world
                    .set(button.0, Style::CLASS, "kind5".into())
                    .unwrap();
                button
            })
            .collect();
        ui.update(bounds(), Duration::ZERO).unwrap();
        for changed in [0, 1, 100] {
            let mut times = Vec::new();
            for index in 0..220 {
                let start = Instant::now();
                for button in &buttons[..changed] {
                    ui.world
                        .set(button.0, ButtonStyle::ENABLED, index % 2 == 1)
                        .unwrap();
                }
                ui.update(bounds(), Duration::ZERO).unwrap();
                if index >= 20 {
                    times.push(start.elapsed())
                }
            }
            times.sort_unstable();
            println!(
                "styled={styled} changed={changed} p50 {:?} p95 {:?} p99 {:?}",
                times[99], times[189], times[197]
            );
        }
    }
}

#[cfg(feature = "runtime")]
#[test]
fn inner_scope_keeps_outer_motion_and_overrides_only_font_size() {
    let (mut ui, parent, title, dirty) = setup();
    let registry = Arc::new(registry(title, dirty));
    let source = r#"column {
        style target="button" font-size=15 {
            animate background { duration = 160ms; easing = "linear" }
        }
        row key="bar" {
            style target="button" font-size=22
            button key="ok" text="OK"
        }
    }"#;
    let screen = registry.mount(&mut ui, parent, &parse(source)).unwrap();
    let button = screen.export::<Button>("ok").unwrap().entity;
    let resolved = Style::resolve(&ui.world, button, "button", State::default());
    assert_eq!(resolved.font_size, Some(22.));
    assert_eq!(
        resolved.animate_background,
        Some(Timing {
            easing: Easing::Linear,
            ..Timing::millis(160)
        })
    );
    #[cfg(feature = "scss")]
    assert_eq!(
        resolved.animate_background,
        syna::css::scss("toolbar.scss", include_str!("../../ui/toolbar.scss"))
            .unwrap()
            .resolve("button", "", State::default())
            .animate_background
    );
}

mod named;
