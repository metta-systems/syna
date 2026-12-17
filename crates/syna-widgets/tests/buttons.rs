use core::time::Duration;
use syna_core::{PaintStyle, Rect, Size};
use syna_input::{Button, Event, Input, PointerChange};
use syna_widgets::{ButtonStyle, Palette, Ui};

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
    use syna_animation::{Frame, Timing, Transition};
    use syna_widgets::{Flex, LayoutStyle};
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
                },
            )
            .unwrap();
        let stats = ui.update_frame(bounds, frame).unwrap();
        assert_eq!(ui.layout.geometry(second.0).unwrap().0.y, 14. + expected);
        assert_eq!(stats.arranged > 0, millis < 150);
        assert_eq!(stats.next_deadline.is_some(), millis < 100);
    }
}
