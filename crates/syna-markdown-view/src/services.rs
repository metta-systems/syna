use {
    super::*,
    syna::{
        a11y::{Request, Subtree, Window},
        components::{
            AccessResult, Accessible, AfterLayout, CommandTarget, Editable, Focusable, ImeTarget,
            Owner,
        },
        edit::{Clipboard, Edit, Operation, Outcome, Status},
    },
};

impl Owner for MarkdownView {
    fn owner(&self) -> Entity {
        self.root()
    }
}

impl Accessible for MarkdownView {
    fn subtree(&self, ui: &Ui, previous: Option<&Window>) -> Option<Subtree> {
        Some(match previous {
            Some(window) => self.accessibility_update(ui, window),
            None => self.accessibility(ui),
        })
    }

    fn request(
        &mut self,
        ui: &mut Ui,
        request: Request,
        clipboard: &mut dyn Clipboard,
    ) -> AccessResult {
        self.route_access(ui, request, clipboard)
    }
}

impl Focusable for MarkdownView {
    fn focus(&self, ui: &mut Ui) -> bool {
        self.focus(ui)
    }
}

impl Editable for MarkdownView {
    fn selection(&self) -> (Caret, Caret) {
        self.selection()
    }

    fn point(
        &mut self,
        ui: &mut Ui,
        position: [f32; 2],
        extend: bool,
        _: &mut dyn Clipboard,
    ) -> bool {
        if self.composing() || (!extend && !ui.input().contains_point(self.root(), position)) {
            return false;
        }
        let Some(local) = ui
            .input()
            .placement(self.root())
            .and_then(|placement| placement.local(position))
        else {
            return false;
        };
        if self.list.key_at(local).is_none() {
            return false;
        }
        self.point(ui, local, extend);
        true
    }
}

impl ImeTarget for MarkdownView {
    fn accepts_ime(&self) -> bool {
        self.editing()
    }

    fn preedit(&mut self, ui: &mut Ui, text: &str, cursor: Option<(usize, usize)>) {
        self.preedit(ui, text.into(), cursor)
    }

    fn commit_ime(&mut self, ui: &mut Ui, text: &str) {
        self.commit_ime(ui, text)
    }

    fn cancel_ime(&mut self, ui: &mut Ui) {
        if self.composition.take().is_some() {
            self.refresh(ui, false)
        }
    }

    fn caret(&self, ui: &Ui) -> Option<Rect> {
        if ui.input().focus() != Some(self.root()) {
            return None;
        }
        let mut local = self.caret()?;
        local.x -= self.caret_origin[0];
        local.y -= self.caret_origin[1];
        let placement = ui.input().placement(self.root())?;
        placement.project(local).intersect(placement.clip)
    }
}

impl CommandTarget for MarkdownView {
    fn status(&self, ui: &Ui, command: &Operation) -> Status {
        if ui.input().focus() != Some(self.root()) || matches!(command, Command::Save) {
            return Status::Unhandled;
        }
        let (anchor, focus) = self.selection();
        let selected = anchor.byte != focus.byte;
        let enabled = match command {
            Command::Copy => selected,
            Command::SelectAll | Command::Custom(Edit::Move { .. } | Edit::Select { .. }) => true,
            _ if !self.editing() => false,
            Command::Cut => selected,
            Command::Undo => self.history.can_undo(),
            Command::Redo => self.history.can_redo(),
            Command::Delete => selected || focus.byte < self.source().len_bytes(),
            Command::Custom(Edit::Backspace) => selected || focus.byte > 0,
            _ => true,
        };
        if enabled && !self.composing() {
            Status::Enabled
        } else {
            Status::Disabled
        }
    }

    fn execute(
        &mut self,
        ui: &mut Ui,
        command: Operation,
        clipboard: &mut dyn Clipboard,
    ) -> Outcome {
        self.command_outcome(ui, command, clipboard)
    }
}

impl AfterLayout for MarkdownView {
    fn after_layout(&mut self, ui: &mut Ui, slot: Rect) -> Result<bool, syna::core::UpdateError> {
        if self.viewport == slot.size {
            return Ok(false);
        }
        self.resize(ui, slot.size);
        self.update(ui).map_err(syna::core::UpdateError::Binding)?;
        Ok(true)
    }
}
