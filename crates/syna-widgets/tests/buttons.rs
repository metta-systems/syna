use {
    core::time::Duration,
    syna_core::{PaintStyle, Rect, Size},
    syna_input::{Button, Event, Input, PointerChange},
    syna_widgets::{ButtonStyle, Palette, Ui},
};

#[test]
fn palette_precedence_and_focus_follow_the_current_geometry() {
    let mut ui = Ui::default();
    ui.reduced_motion = true;
    let column = ui.column();
    let button = column.button(&mut ui, "Save");
    let colors = Palette {
        normal: 1,
        hovered: 2,
        pressed: 3,
        disabled: 4,
        focus: 5,
    };
    ui.world
        .set(column.0, ButtonStyle::PALETTE, colors)
        .unwrap();
    let face = ui.world.children(button.0).next().unwrap();
    let bounds = Rect {
        size: Size {
            width: 200.,
            height: 100.,
        },
        ..Default::default()
    };
    let update = |ui: &mut Ui, x, expected_face, expected_border| {
        column.arrange(ui, Rect { x, ..bounds }, 48.);
        ui.update(bounds, Duration::ZERO).unwrap();
        let color = |entity| {
            ui.world
                .resolve(entity, PaintStyle::BACKGROUND)
                .unwrap()
                .value
                .color
        };
        assert_eq!(
            (color(face), color(button.0)),
            (expected_face, expected_border)
        );
    };
    let pointer = |change| Event {
        input: Input::Pointer {
            kind: Default::default(),
            id: 0,
            position: [15., 15.],
            change,
        },
        modifiers: Default::default(),
        at: Duration::ZERO,
    };
    update(&mut ui, 0., 1, 1);
    ui.dispatch(&pointer(PointerChange::Move));
    update(&mut ui, 0., 2, 2);
    update(&mut ui, 30., 1, 1);
    update(&mut ui, 0., 2, 2);
    ui.dispatch(&pointer(PointerChange::Down(Button::Primary)));
    update(&mut ui, 0., 3, 5);
    update(&mut ui, 30., 1, 5);
    update(&mut ui, 0., 3, 5);
    ui.world.set(button.0, ButtonStyle::ENABLED, false).unwrap();
    update(&mut ui, 0., 4, 4);
    assert_eq!(ui.input().capture(0), None);
    assert_eq!(
        ui.dispatch(&pointer(PointerChange::Up(Button::Primary))),
        None
    );
    ui.world.set(button.0, ButtonStyle::ENABLED, true).unwrap();
    update(&mut ui, 0., 2, 2);
}

#[test]
fn motion_retargets_without_moving_layout_and_despawn_cancels_deadlines() {
    let mut ui = Ui::default();
    let column = ui.column();
    let button = column.button(&mut ui, "Save");
    let bounds = Rect {
        size: Size {
            width: 160.,
            height: 120.,
        },
        ..Default::default()
    };
    let press = Event {
        input: Input::Pointer {
            kind: Default::default(),
            id: 0,
            position: [20., 12.],
            change: PointerChange::Down(Button::Primary),
        },
        modifiers: Default::default(),
        at: Duration::ZERO,
    };
    let frame = |ui: &mut Ui, millis| ui.update(bounds, Duration::from_millis(millis)).unwrap();
    let position = |ui: &Ui| {
        ui.layout
            .paint_geometry(&ui.world, button.0)
            .unwrap()
            .in_window(None)
            .bounds
            .y
    };
    frame(&mut ui, 0);
    ui.dispatch(&press);
    assert!(frame(&mut ui, 10).next_deadline.is_some());
    assert_eq!(frame(&mut ui, 50).arranged, 0);
    assert_eq!(position(&ui), 1.75);
    let cancel = Event {
        input: Input::Pointer {
            kind: Default::default(),
            id: 0,
            position: [20., 12.],
            change: PointerChange::Cancel,
        },
        ..press.clone()
    };
    ui.dispatch(&cancel);
    frame(&mut ui, 50);
    assert_eq!(position(&ui), 1.75);
    assert_eq!(frame(&mut ui, 110).measured, 0);
    assert_eq!(position(&ui), 1.75 / 8.);
    ui.reduced_motion = true;
    assert_eq!(frame(&mut ui, 111).next_deadline, None);
    assert_eq!(position(&ui), 0.);
    ui.reduced_motion = false;
    ui.dispatch(&press);
    assert!(frame(&mut ui, 120).next_deadline.is_some());
    ui.world.despawn(column.0);
    assert_eq!(frame(&mut ui, 121).next_deadline, None);
}

#[test]
fn numeric_transition_remeasures_only_when_the_layout_property_changes() {
    use {
        syna_animation::{Frame, Timing, Transition},
        syna_widgets::{Flex, LayoutStyle},
    };
    let mut ui = Ui::default();
    let column = ui.column();
    column.label(&mut ui, "First");
    let second = column.label(&mut ui, "Second");
    let bounds = Rect {
        size: Size {
            width: 160.,
            height: 100.,
        },
        ..Default::default()
    };
    let mut gap = Transition::settled(0f32);
    gap.retarget(Duration::ZERO, 16., Timing::millis(100));
    for (millis, expected) in [(0, 0.), (50, 14.), (100, 16.), (150, 16.)] {
        let now = Duration::from_millis(millis);
        let mut frame = Frame::new(now, false);
        ui.world
            .set(
                column.0,
                LayoutStyle::CONTAINER,
                Flex {
                    gap: frame.sample(&mut gap),
                    ..Default::default()
                }
                .into(),
            )
            .unwrap();
        let stats = ui.update_frame(bounds, frame).unwrap();
        assert_eq!(ui.layout.geometry(second.0).unwrap().0.y, 14. + expected);
        assert_eq!(stats.arranged > 0, millis < 150);
        assert_eq!(stats.next_deadline.is_some(), millis < 100);
    }
}

#[test]
fn paint_skips_widgets_and_input_while_bound_text_restyles_only_its_owner() {
    use syna_core::{Background, Label};
    let mut ui = Ui::default();
    let column = ui.column();
    let first = column.button(&mut ui, "First");
    let second = column.button(&mut ui, "Second");
    let face = ui.world.children(first.0).next().unwrap();
    let text = ui.world.children(face).next().unwrap();
    let value = ui.world.signal(1u32);
    ui.world
        .bind(text, Label::TEXT, move |context| {
            Ok(context.read(value)?.to_string())
        })
        .unwrap();
    let bounds = Rect {
        size: Size {
            width: 300.,
            height: 200.,
        },
        ..Default::default()
    };
    let update = |ui: &mut Ui| ui.update(bounds, Duration::ZERO).unwrap();
    update(&mut ui);
    assert_eq!(ui.widget_visits(), 2);
    ui.world
        .set(
            face,
            PaintStyle::BACKGROUND,
            Background {
                bounds: None,
                color: 123,
            },
        )
        .unwrap();
    update(&mut ui);
    assert_eq!((ui.input().commit_visits(), ui.widget_visits()), (0, 0));
    ui.world.set_signal(value, 2).unwrap();
    update(&mut ui);
    assert_eq!(ui.widget_visits(), 1);
    assert_eq!(ui.semantics(first.0).unwrap().name, "2");
    assert_eq!(ui.semantics(second.0).unwrap().name, "Second");
    ui.world
        .set(
            column.0,
            ButtonStyle::PALETTE,
            Palette {
                normal: 0xff,
                ..Default::default()
            },
        )
        .unwrap();
    ui.reduced_motion = true;
    update(&mut ui);
    assert_eq!(ui.widget_visits(), 2);
    // The local face color wins until cleared.
    assert_eq!(
        ui.world
            .resolve(face, PaintStyle::BACKGROUND)
            .unwrap()
            .value
            .color,
        123
    );
    ui.world.clear(face, PaintStyle::BACKGROUND).unwrap();
    update(&mut ui);
    assert_eq!(
        ui.world
            .resolve(face, PaintStyle::BACKGROUND)
            .unwrap()
            .value
            .color,
        0xff
    );
    assert_eq!(update(&mut ui).next_deadline, None);
    assert_eq!((ui.input().commit_visits(), ui.widget_visits()), (0, 0));
}

#[test]
fn only_active_reveals_resample_and_the_last_offset_stays_cached() {
    use syna_core::Label;
    let mut ui = Ui::default();
    let column = ui.column();
    let first = column.label(&mut ui, "one");
    let second = column.label(&mut ui, "two");
    first.reveal_on_change(&mut ui);
    second.reveal_on_change(&mut ui);
    let bounds = Rect {
        size: Size {
            width: 160.,
            height: 120.,
        },
        ..Default::default()
    };
    let update = |ui: &mut Ui, ms| ui.update(bounds, Duration::from_millis(ms)).unwrap();
    update(&mut ui, 0);
    ui.world
        .set(first.0, Label::TEXT, "new".to_owned())
        .unwrap();
    for time in [10, 70, 130] {
        assert!(update(&mut ui, time).next_deadline.is_some());
        assert_eq!(ui.widget_visits(), 1);
        assert!(ui.input().commit_visits() > 0);
    }
    assert_eq!(update(&mut ui, 190).next_deadline, None);
    assert_eq!(update(&mut ui, 200).next_deadline, None);
    assert_eq!((ui.input().commit_visits(), ui.widget_visits()), (0, 0));
}

#[test]
fn keyboard_focus_updates_both_buttons_without_rebuilding_hit_geometry() {
    use syna_input::Key;
    let mut ui = Ui::default();
    ui.reduced_motion = true;
    let column = ui.column();
    let first = column.button(&mut ui, "First");
    let second = column.button(&mut ui, "Second");
    let bounds = Rect {
        size: Size {
            width: 240.,
            height: 180.,
        },
        ..Default::default()
    };
    let update = |ui: &mut Ui| ui.update(bounds, Duration::ZERO).unwrap();
    let tab = Event {
        at: Duration::ZERO,
        input: Input::Key {
            key: Key::Tab,
            pressed: true,
            repeat: false,
        },
        modifiers: Default::default(),
    };
    update(&mut ui);
    ui.dispatch(&tab);
    update(&mut ui);
    assert!(ui.semantics(first.0).unwrap().focused);
    ui.dispatch(&tab);
    update(&mut ui);
    assert!(!ui.semantics(first.0).unwrap().focused);
    assert!(ui.semantics(second.0).unwrap().focused);
    assert_eq!((ui.input().commit_visits(), ui.widget_visits()), (0, 2));
    assert_eq!(update(&mut ui).next_deadline, None);
    assert_eq!((ui.input().commit_visits(), ui.widget_visits()), (0, 0));
}

#[test]
fn button_tokens_yield_to_palette_and_bound_text_and_restore_inherited_size() {
    use {
        syna_core::TextStyle,
        syna_theme::{Colors, Theme},
    };
    let mut ui = Ui::default();
    ui.reduced_motion = true;
    let column = ui.column();
    let first = column.button(&mut ui, "First");
    let second = column.button(&mut ui, "Second");
    let face = ui.world.children(first.0).next().unwrap();
    let label = ui.world.children(face).next().unwrap();
    let other_face = ui.world.children(second.0).next().unwrap();
    ui.world.set(column.0, TextStyle::SIZE, 16.).unwrap();
    ui.world
        .set(second.0, ButtonStyle::PALETTE, Palette::default())
        .unwrap();
    ui.world.bind(label, TextStyle::COLOR, |_| Ok(123)).unwrap();
    let bounds = Rect {
        size: Size {
            width: 200.,
            height: 100.,
        },
        ..Default::default()
    };
    column.arrange(&mut ui, bounds, 48.);
    ui.update(bounds, Duration::ZERO).unwrap();
    Colors::DARK.apply(&mut ui.world).unwrap();
    let stats = ui.update(bounds, Duration::ZERO).unwrap();
    assert_eq!((stats.measured, stats.arranged), (0, 0));
    let background = |entity| {
        ui.world
            .resolve(entity, PaintStyle::BACKGROUND)
            .unwrap()
            .value
            .color
    };
    assert_eq!(background(face), Colors::DARK.control);
    assert_eq!(background(other_face), Colors::LIGHT.control);
    assert_eq!(
        ui.world.resolve(label, TextStyle::COLOR).unwrap().value,
        123
    );
    for (scale, expected) in [(1.25, 20.), (1., 16.)] {
        ui.world.set_theme(Theme::SCALE, Some(scale)).unwrap();
        ui.update(bounds, Duration::ZERO).unwrap();
        assert_eq!(
            ui.world.resolve(label, TextStyle::SIZE).unwrap().value,
            expected
        );
    }
}

#[test]
fn icon_tracks_display_scale_and_keeps_the_bound_caption_when_missing() {
    use syna_core::{Bitmap, Label, LayoutStyle};
    let mut ui = Ui::default();
    let button = ui.row().button(&mut ui, "Open");
    let label = button.label(&ui).unwrap().0;
    let face = ui.world.parent(label).unwrap();
    let caption = ui.world.signal("Open".to_owned());
    ui.world
        .bind(label, Label::TEXT, move |context| context.read(caption))
        .unwrap();
    let bounds = Rect {
        size: Size {
            width: 320.,
            height: 48.,
        },
        ..Default::default()
    };
    button.icon(&mut ui, "open", true);
    ui.update(bounds, Duration::ZERO).unwrap();
    assert!(ui.world.resolve(label, LayoutStyle::OVERLAY).is_none());
    ui.set_icon_resolver(|name, pixels, _| {
        (name == "open").then(|| Bitmap {
            width: pixels,
            height: pixels,
            pixels: vec![255; 4 * usize::from(pixels).pow(2)].into(),
        })
    });
    ui.update(bounds, Duration::ZERO).unwrap();
    let image = ui.world.children(face).next().unwrap();
    let size = ui.layout.geometry(image).unwrap().0.size;
    assert_eq!(
        size,
        Size {
            width: 18.,
            height: 18.
        }
    );
    assert!(ui.world.resolve(label, LayoutStyle::OVERLAY).is_some());
    ui.world.set_signal(caption, "Abrir".to_owned()).unwrap();
    ui.set_icon_scale(1.5);
    ui.update(bounds, Duration::ZERO).unwrap();
    assert_eq!(ui.semantics(button.0).unwrap().name, "Abrir");
    assert_eq!(ui.layout.geometry(image).unwrap().0.size, size);
    assert_eq!(
        ui.world
            .resolve(image, PaintStyle::BITMAP)
            .unwrap()
            .value
            .width,
        27
    );
    button.icon(&mut ui, "open", false);
    ui.update(bounds, Duration::ZERO).unwrap();
    assert!(ui.world.resolve(label, LayoutStyle::OVERLAY).is_none());
    assert_eq!(ui.world.children(face).count(), 2);
    button.icon(&mut ui, "missing", true);
    ui.update(bounds, Duration::ZERO).unwrap();
    assert!(!ui.world.contains(image));
    assert_eq!(ui.world.children(face).collect::<Vec<_>>(), [label]);
    assert!(ui.world.resolve(label, LayoutStyle::OVERLAY).is_none());
}
