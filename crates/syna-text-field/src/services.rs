use {
    super::*,
    syna::{
        components::{
            AccessResult, Accessible, CommandTarget, Editable, Focusable, ImeTarget, Owner,
        },
        edit::{Caret, Status},
    },
};

impl Owner for MountedField {
    fn owner(&self) -> Entity {
        self.root()
    }
}

impl Accessible for MountedField {
    fn subtree(&self, ui: &Ui, _: Option<&a11y::Window>) -> Option<Subtree> {
        self.accessibility(ui)
    }

    fn request(
        &mut self,
        ui: &mut Ui,
        request: Request,
        clipboard: &mut dyn Clipboard,
    ) -> AccessResult {
        if self.accessible_request(ui, request, clipboard) {
            AccessResult::Handled
        } else {
            AccessResult::Unhandled
        }
    }
}

impl Focusable for MountedField {
    fn focus(&self, ui: &mut Ui) -> bool {
        self.focus(ui)
    }
}

impl Editable for MountedField {
    fn selection(&self) -> (Caret, Caret) {
        self.editor().selection()
    }

    fn point(
        &mut self,
        ui: &mut Ui,
        position: [f32; 2],
        extend: bool,
        clipboard: &mut dyn Clipboard,
    ) -> bool {
        self.point(ui, position, extend, clipboard)
    }
}

impl ImeTarget for MountedField {
    fn accepts_ime(&self) -> bool {
        true
    }

    fn preedit(&mut self, ui: &mut Ui, text: &str, cursor: Option<(usize, usize)>) {
        self.preedit(ui, text, cursor)
    }

    fn commit_ime(&mut self, ui: &mut Ui, text: &str) {
        self.commit_ime(ui, text)
    }

    fn cancel_ime(&mut self, ui: &mut Ui) {
        if self.editor().composition().is_some() {
            self.field.preedit(ui, "", None);
            self.reveal = true;
        }
    }

    fn caret(&self, ui: &Ui) -> Option<Rect> {
        self.caret(ui)
    }
}

impl CommandTarget for MountedField {
    fn status(&self, ui: &Ui, command: &Operation) -> Status {
        if self.focused(ui) {
            self.editor().status(command)
        } else {
            Status::Unhandled
        }
    }

    fn execute(
        &mut self,
        ui: &mut Ui,
        command: Operation,
        clipboard: &mut dyn Clipboard,
    ) -> Outcome {
        self.command(ui, command, clipboard)
    }
}

impl syna::components::AfterLayout for MountedField {
    fn after_layout(&mut self, ui: &mut Ui, slot: Rect) -> Result<bool, syna::core::UpdateError> {
        if self.size == slot.size || slot.size.width <= 0. || slot.size.height <= 0. {
            return Ok(false);
        }
        self.update(ui, slot.size);
        Ok(true)
    }
}
