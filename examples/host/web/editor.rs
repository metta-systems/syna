//! Exercise the standard text field through the portable host contract.
use {
    syna::{
        a11y,
        edit::{Edit, Lines},
        extract::Extractor,
        host::{Application, Event, Frame, HostContext, editor_key},
        input::{Button, PointerChange},
        messaging::Handler,
        prelude::*,
    },
    syna_text_field::{MountedField, TextField},
};

pub struct Notes {
    ui: Ui,
    extractor: Extractor,
    field: MountedField,
}

impl Notes {
    pub fn new() -> Self {
        let mut ui = Ui::default();
        ui.layout.set_text(host_demo::fonts(), 1.);
        let panel = ui.container(Absolute::default());
        let field = TextField::mount(
            &mut ui,
            panel,
            syna::tr!("Notes"),
            "A😀B",
            Lines::Multiple,
            Size {
                width: 320.,
                height: 100.,
            },
        )
        .unwrap();
        ui.world
            .set(
                field.root(),
                Attached::<AbsolutePlacement>::VALUE,
                AbsolutePlacement {
                    left: Some(0.),
                    right: Some(0.),
                    top: Some(0.),
                    bottom: Some(0.),
                    ..Default::default()
                },
            )
            .unwrap();
        Self {
            ui,
            field,
            extractor: Extractor::default(),
        }
    }
}

impl Handler<(), HostContext<'_>> for Notes {
    fn handle(&mut self, _: (), _: &mut HostContext<'_>) {}
}

impl Application for Notes {
    type Message = ();
    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }

    fn semantics(&self, window: &mut a11y::Window) {
        self.ui
            .accessibility(window, "Editor", self.field.accessibility(&self.ui));
    }

    fn event(&mut self, event: Event, host: &mut HostContext<'_>) {
        match event {
            Event::Access(request) => {
                self.field
                    .accessible_request(&mut self.ui, request, host.clipboard);
            }
            Event::Preedit(text, range) => self.field.preedit(&mut self.ui, &text, range),
            Event::Commit(text) => self.field.commit_ime(&mut self.ui, &text),
            Event::CancelIme => self.field.commit_ime(&mut self.ui, ""),
            Event::Key {
                key,
                text,
                pressed: true,
                modifiers,
                ..
            } => {
                if let Some(operation) = editor_key(&key, text.as_deref(), modifiers, Edit::Newline)
                {
                    self.field.command(&mut self.ui, operation, host.clipboard);
                }
            }
            Event::Pointer {
                position,
                change: PointerChange::Down(Button::Primary),
                modifiers,
                ..
            } => {
                self.field
                    .point(&mut self.ui, position, modifiers.shift, host.clipboard);
            }
            _ => return,
        }
        host.request_redraw();
    }

    fn frame(&mut self, host: &mut HostContext<'_>) -> Frame {
        let size = host.viewport.size;
        self.field.update(&mut self.ui, size);
        let stats = self
            .ui
            .update(
                Rect {
                    size,
                    ..Default::default()
                },
                host.now,
            )
            .unwrap();
        let transaction = self
            .extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap();
        Frame { transaction, stats }
    }
}
