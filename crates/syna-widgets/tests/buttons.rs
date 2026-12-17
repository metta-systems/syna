use std::time::Duration;
use syna_core::{PaintStyle, Rect, Size};
use syna_input::{Button, Event, Input, PointerChange};
use syna_widgets::{ButtonStyle, Palette, Ui};

#[test]
fn palette_precedence_and_focus_follow_the_current_geometry() {
    let mut ui = Ui::default();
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
