use {
    core::time::Duration,
    syna_core::{Entity, Label, LayoutStyle, Rect, Size, Tooltip},
    syna_input::{Button, Event, Input, Key, PointerChange},
    syna_widgets::Ui,
};

const WINDOW: Rect = Rect {
    x: 0.,
    y: 0.,
    size: Size {
        width: 240.,
        height: 120.,
    },
};

fn send(ui: &mut Ui, ms: u64, input: Input) {
    ui.dispatch(&Event {
        at: Duration::from_millis(ms),
        modifiers: Default::default(),
        input,
    });
}

fn hover(ui: &mut Ui, ms: u64, point: [f32; 2]) {
    send(
        ui,
        ms,
        Input::Pointer {
            kind: Default::default(),
            id: 0,
            position: point,
            change: PointerChange::Move,
        },
    );
}

fn key(ui: &mut Ui, key: Key) {
    send(
        ui,
        0,
        Input::Key {
            key,
            pressed: true,
            repeat: false,
        },
    );
}

fn popup(ui: &Ui) -> Option<(Entity, Rect, String)> {
    let root = ui.world.roots().nth(1)?;
    let panel = ui.world.children(root).next()?;
    let label = ui.world.children(panel).next()?;
    Some((
        root,
        ui.layout.geometry(panel)?.0,
        ui.world.resolve(label, Label::TEXT)?.value,
    ))
}

#[test]
fn hover_wakes_once_tracks_bound_text_and_dismisses_without_moving_owner() {
    let mut ui = Ui::default();
    ui.reduced_motion = true;
    let button = ui.column().button(&mut ui, "Open");
    let help = ui.world.signal(String::from("Open an object"));
    ui.world
        .bind(button.0, Tooltip::TEXT, move |context| context.read(help))
        .unwrap();
    let tick = |ui: &mut Ui, ms| ui.update(WINDOW, Duration::from_millis(ms)).unwrap();
    tick(&mut ui, 0);
    let anchor = ui.layout.geometry(button.0).unwrap();
    hover(&mut ui, 10, [10., 10.]);
    assert_eq!(
        tick(&mut ui, 10).next_deadline,
        Some(Duration::from_millis(510))
    );
    hover(&mut ui, 400, [12., 11.]);
    tick(&mut ui, 509);
    assert!(popup(&ui).is_none());
    assert_eq!(tick(&mut ui, 510).next_deadline, None);
    let (root, rect, text) = popup(&ui).unwrap();
    assert_eq!(text, "Open an object");
    assert!(rect.y >= anchor.0.y + anchor.0.size.height);
    assert_eq!(ui.layout.geometry(button.0).unwrap(), anchor);
    assert!(tick(&mut ui, 511).changed.is_empty());
    assert!(ui.world.contains(root));
    ui.world.set_signal(help, "Updated".into()).unwrap();
    tick(&mut ui, 520);
    assert_eq!(popup(&ui).unwrap().2, "Updated");
    send(
        &mut ui,
        530,
        Input::Pointer {
            kind: Default::default(),
            id: 0,
            position: [12., 11.],
            change: PointerChange::Down(Button::Primary),
        },
    );
    tick(&mut ui, 530);
    assert!(popup(&ui).is_none());
    assert_eq!(ui.input().capture(0), Some(button.0));
}

#[test]
fn focus_help_is_exposed_once_and_escape_preserves_focus() {
    let mut ui = Ui::default();
    let button = ui.column().button(&mut ui, "Next");
    ui.world
        .set(button.0, Tooltip::TEXT, "Next page".into())
        .unwrap();
    ui.update(WINDOW, Duration::ZERO).unwrap();
    key(&mut ui, Key::Tab);
    ui.update(WINDOW, Duration::ZERO).unwrap();
    assert_eq!(popup(&ui).unwrap().2, "Next page");
    let mut tree = syna_a11y::Window::default();
    ui.accessibility(&mut tree, "test", []);
    assert_eq!(tree.nodes.len(), 2);
    assert_eq!(
        tree.nodes[&tree.focus()].tooltip.as_deref(),
        Some("Next page")
    );
    key(&mut ui, Key::Escape);
    ui.update(WINDOW, Duration::ZERO).unwrap();
    assert_eq!(ui.input().focus(), Some(button.0));
    assert!(popup(&ui).is_none());
}

#[test]
fn passive_help_flips_above_and_disappears_on_unmount() {
    let mut ui = Ui::default();
    let label = ui.column().label(&mut ui, "Info");
    ui.world
        .set(
            label.0,
            LayoutStyle::OVERLAY,
            Rect {
                x: 202.,
                y: 94.,
                size: Size {
                    width: 38.,
                    height: 26.,
                },
            },
        )
        .unwrap();
    ui.world
        .set(label.0, Tooltip::TEXT, "More information".into())
        .unwrap();
    ui.update(WINDOW, Duration::ZERO).unwrap();
    hover(&mut ui, 0, [210., 101.]);
    ui.update(WINDOW, Duration::from_secs(1)).unwrap();
    let (_, rect, _) = popup(&ui).unwrap();
    assert!(rect.y + rect.size.height <= 94.);
    assert!(rect.x + rect.size.width <= 240.);
    assert_eq!(ui.input().hovered(), None);
    ui.world.despawn(label.0);
    ui.update(WINDOW, Duration::from_secs(2)).unwrap();
    assert!(popup(&ui).is_none());
}

#[test]
fn captured_pen_cannot_show_help_and_does_not_block_mouse_help() {
    let mut ui = Ui::default();
    let button = ui.column().button(&mut ui, "Open");
    ui.world
        .set(button.0, Tooltip::TEXT, "Open object".into())
        .unwrap();
    let tick = |ui: &mut Ui, ms| ui.update(WINDOW, Duration::from_millis(ms)).unwrap();
    tick(&mut ui, 0);
    let pen = |change| Input::Pointer {
        id: 42,
        kind: syna_input::PointerKind::Pen(Default::default()),
        position: [10., 10.],
        change,
    };
    send(&mut ui, 1, pen(PointerChange::Down(Button::Primary)));
    send(&mut ui, 2, pen(PointerChange::Move));
    tick(&mut ui, 2);
    tick(&mut ui, 600);
    assert_eq!(ui.input().capture(42), Some(button.0));
    assert!(popup(&ui).is_none());
    hover(&mut ui, 610, [10., 10.]);
    tick(&mut ui, 610);
    send(&mut ui, 700, pen(PointerChange::Cancel));
    tick(&mut ui, 1110);
    assert_eq!(popup(&ui).unwrap().2, "Open object");
}
