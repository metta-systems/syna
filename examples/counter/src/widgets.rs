//! Headless widget replay shared by the desktop test and the Metta guest.
use {
    alloc::sync::Arc,
    core::time::Duration,
    syna_core::{FrameStats, Label, Rect, Size},
    syna_input::{Button, Event, Input, Key, PointerChange},
    syna_l10n::{Catalog, Table, tr},
    syna_widgets::{Action, Attached, FlexItem, Localization, Ui},
};

const SPANISH: Table<'static> = Table {
    keys: &[
        ("Add", Some("counter"), "add"),
        ("Reset", None, "reset"),
        ("Count", None, "count"),
    ],
    entries: &[
        ("add", "add = Sumar"),
        ("reset", "reset = Reiniciar"),
        ("count", "count = Cuenta"),
    ],
};

fn dispatch(ui: &mut Ui, input: Input) -> Option<Action> {
    ui.dispatch(&Event {
        at: Duration::ZERO,
        modifiers: Default::default(),
        input,
    })
}

pub(super) const WIDTH: u16 = 320;
pub(super) const HEIGHT: u16 = 128;

pub fn replay() {
    replay_with_text(None);
}

pub(super) fn replay_with_text(
    engine: Option<syna_text::Text>,
) -> Option<Arc<syna_text::Paragraph>> {
    replay_observed(engine, |_, _| {}).0
}

pub(super) struct Counter {
    pub ui: Ui,
    pub count: syna_core::Signal<u32>,
    pub add: syna_widgets::Button,
}

pub(super) fn bounds() -> Rect {
    Rect {
        size: Size {
            width: WIDTH.into(),
            height: HEIGHT.into(),
        },
        ..Rect::default()
    }
}

pub(super) fn replay_observed(
    engine: Option<syna_text::Text>,
    mut observe: impl FnMut(&Ui, &FrameStats),
) -> (Option<Arc<syna_text::Paragraph>>, Counter) {
    let bounds = bounds();
    let mut update = |ui: &mut Ui| {
        let frame = ui.update(bounds, Duration::ZERO).unwrap();
        observe(ui, &frame);
        frame.passes
    };
    let mut ui = Ui::default();
    ui.reduced_motion = true;
    if let Some(engine) = engine {
        ui.layout.set_text(engine, 1.);
    }
    let column = ui.column();
    let heading = column.localized_label(&mut ui, tr!("Count"));
    let count = ui.world.signal(0u32);
    let value = column.label(&mut ui, "");
    ui.world
        .bind(value.0, Label::TEXT, move |context| {
            Ok(alloc::format!("{}", context.read(count)?))
        })
        .unwrap();

    let row = column.row(&mut ui, 8.);
    let add = row.localized_button(&mut ui, tr!("Add"; context = "counter"));
    let reset = row.localized_button(&mut ui, tr!("Reset"));
    for button in [add, reset] {
        ui.world
            .set(
                button.0,
                Attached::<FlexItem>::VALUE,
                FlexItem {
                    grow: 1.,
                    min: Size {
                        width: 0.,
                        height: 48.,
                    },
                    ..Default::default()
                },
            )
            .unwrap();
    }
    update(&mut ui);
    assert_eq!(ui.semantics(add.0).unwrap().name, "Add");
    let spanish = Arc::new(Catalog::from_table("es", SPANISH).unwrap());
    ui.world
        .set(column.0, Localization::CATALOG, Some(spanish))
        .unwrap();
    update(&mut ui);
    assert_eq!(ui.semantics(heading.0).unwrap().name, "Cuenta");
    assert_eq!(ui.semantics(add.0).unwrap().name, "Sumar");
    assert_eq!(ui.semantics(reset.0).unwrap().name, "Reiniciar");

    let (bounds, clip) = ui.layout.geometry(add.0).unwrap();
    let visible = bounds.intersect(clip).unwrap();
    let position = [
        visible.x + visible.size.width / 2.,
        visible.y + visible.size.height / 2.,
    ];
    let pointer = |change| Input::Pointer {
        kind: Default::default(),
        id: 0,
        position,
        change,
    };
    assert_eq!(
        dispatch(&mut ui, pointer(PointerChange::Down(Button::Primary))),
        None
    );
    update(&mut ui);
    assert!(ui.semantics(add.0).unwrap().pressed);
    assert_eq!(
        dispatch(&mut ui, pointer(PointerChange::Up(Button::Primary))),
        Some(Action::Activate(add))
    );
    ui.world.set_signal(count, 1).unwrap();
    update(&mut ui);
    assert_eq!(ui.semantics(value.0).unwrap().name, "1");

    let key = |key, pressed| Input::Key {
        key,
        pressed,
        repeat: false,
    };
    assert_eq!(dispatch(&mut ui, key(Key::Tab, true)), None);
    assert_eq!(dispatch(&mut ui, key(Key::Tab, false)), None);
    update(&mut ui);
    assert!(ui.semantics(reset.0).unwrap().focused);
    assert_eq!(dispatch(&mut ui, key(Key::Enter, true)), None);
    assert_eq!(
        dispatch(&mut ui, key(Key::Enter, false)),
        Some(Action::Activate(reset))
    );
    ui.world.set_signal(count, 0).unwrap();
    update(&mut ui);
    assert_eq!(ui.semantics(value.0).unwrap().name, "0");
    assert_eq!(update(&mut ui), [0; 7]);
    assert_eq!(ui.binding_evaluations(), 0);
    (
        ui.layout.label(heading.0).unwrap().paragraph.clone(),
        Counter { ui, count, add },
    )
}

#[test]
fn localized_counter_responds_to_pointer_and_keyboard() {
    replay();
}
