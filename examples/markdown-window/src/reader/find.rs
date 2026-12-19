use super::*;
use syna::edit::{Edit, Lines};
use syna_text_field::{MountedField, TextField};
use winit::keyboard::{Key, ModifiersState, NamedKey};

pub(super) struct Find {
    panel: Container,
    caption: LabelHandle,
    pub field: MountedField,
    pending_focus: bool,
    missed: bool,
}

impl Reader {
    pub fn find_focused(&self) -> bool {
        self.find
            .as_ref()
            .is_some_and(|find| find.field.focused(&self.ui))
    }
    pub fn text_input_focused(&self) -> bool {
        self.find_focused() || self.editor_focused()
    }
    pub fn input_caret(&self) -> Option<Rect> {
        if self.find_focused() {
            self.find.as_ref()?.field.caret(&self.ui)
        } else {
            self.view.caret()
        }
    }
    pub fn preedit(&mut self, text: String, cursor: Option<(usize, usize)>) {
        if let Some(find) = &mut self.find
            && find.field.focused(&self.ui)
        {
            find.field.preedit(&mut self.ui, &text, cursor);
        } else if self.view.editing() {
            self.view.preedit(&mut self.ui, text, cursor);
        }
    }
    pub fn commit_ime(&mut self, text: &str) {
        if let Some(find) = &mut self.find
            && find.field.focused(&self.ui)
        {
            find.field.commit_ime(&mut self.ui, text);
        } else {
            self.view.commit_ime(&mut self.ui, text);
        }
    }
    fn open_find(&mut self) {
        if let Some(find) = &mut self.find {
            find.field.focus(&mut self.ui);
            find.field
                .command(&mut self.ui, Command::SelectAll, self.clipboard.as_mut());
            return;
        }
        // Covered labels would otherwise remain in the automatic accessibility tree.
        if let Some((words, credit)) = self.status_labels.take() {
            self.ui.world.despawn(words.0);
            self.ui.world.despawn(credit.0);
        }
        let panel = self.controls.child(&mut self.ui, Absolute::default());
        let caption = panel.localized_label(&mut self.ui, tr!("Find"));
        self.ui
            .world
            .set(
                caption.0,
                Attached::<AbsolutePlacement>::VALUE,
                AbsolutePlacement {
                    left: Some(4.),
                    top: Some(12.),
                    width: Some(82.),
                    ..Default::default()
                },
            )
            .unwrap();
        let field = TextField::mount(
            &mut self.ui,
            panel,
            tr!("Find in document"),
            "",
            Lines::Single,
            Size {
                width: 120.,
                height: 30.,
            },
        )
        .unwrap();
        self.find = Some(Find {
            panel,
            caption,
            field,
            pending_focus: true,
            missed: false,
        });
    }
    pub(super) fn layout_find(&mut self, colors: Colors) {
        let Some(find) = &mut self.find else {
            return;
        };
        let compact = self.size.width < COMPACT_WIDTH;
        let inset = if compact { 14. } else { 154. };
        let width = (self.size.width - 2. * inset - 94.).max(1.);
        fill(&mut self.ui, find.panel.0, colors.surface);
        self.ui
            .world
            .set_style(
                find.caption.0,
                TextStyle::COLOR,
                if find.missed {
                    colors.emphasis
                } else {
                    colors.text
                },
            )
            .unwrap();
        self.ui
            .world
            .set(
                find.panel.0,
                Attached::<AbsolutePlacement>::VALUE,
                AbsolutePlacement {
                    left: Some(inset),
                    right: Some(inset),
                    bottom: Some(if compact { FOOTER } else { 10. }),
                    height: Some(STATUS_HEIGHT),
                    ..Default::default()
                },
            )
            .unwrap();
        self.ui
            .world
            .set(
                find.field.root(),
                Attached::<AbsolutePlacement>::VALUE,
                AbsolutePlacement {
                    left: Some(90.),
                    width: Some(width),
                    top: Some(8.),
                    height: Some(30.),
                    ..Default::default()
                },
            )
            .unwrap();
        find.field.update(&mut self.ui, Size { width, height: 30. });
    }
    pub(super) fn focus_new_find(&mut self) {
        if let Some(find) = &mut self.find
            && find.pending_focus
        {
            find.pending_focus = !find.field.focus(&mut self.ui);
        }
    }
    fn next_match(&mut self) {
        let find = self.find.as_mut().unwrap();
        let query = find.field.editor().text();
        if query.is_empty() {
            return;
        }
        let source = self.view.document().source();
        let start = self.view.selection().1.byte;
        let next = source[start..]
            .find(query)
            .map(|offset| start + offset)
            .or_else(|| source.find(query));
        if find.missed != next.is_none() {
            find.missed = next.is_none();
            self.ui.bind_message(
                find.caption,
                if find.missed {
                    tr!("No match")
                } else {
                    tr!("Find")
                },
            );
        }
        if let Some(offset) = next {
            let end = offset + query.len();
            self.view.focus(&mut self.ui);
            self.view.command(
                &mut self.ui,
                Command::Custom(Edit::Select {
                    anchor: Caret::at(offset),
                    focus: Caret::at(end),
                }),
                self.clipboard.as_mut(),
            );
            find.field.focus(&mut self.ui);
        }
    }
    pub(super) fn find_key(
        &mut self,
        key: &Key,
        text: Option<&str>,
        modifiers: ModifiersState,
        repeat: bool,
    ) -> bool {
        if self
            .find
            .as_ref()
            .is_some_and(|find| find.field.editor().composition().is_some())
        {
            return true;
        }
        if (modifiers.super_key() || modifiers.control_key())
            && matches!(key,Key::Character(letter) if letter.eq_ignore_ascii_case("f"))
        {
            if !repeat {
                self.open_find();
            }
            return true;
        }
        if self.find.is_some() && *key == Key::Named(NamedKey::Escape) {
            let find = self.find.take().unwrap();
            self.ui.world.despawn(find.panel.0);
            let words = self
                .status
                .localized_label(&mut self.ui, word_count_message(self.last_count));
            let credit = self
                .status
                .localized_label(&mut self.ui, editor_message(&self.gender));
            self.status_labels = Some((words, credit));
            self.view.focus(&mut self.ui);
            return true;
        }
        if !self.find_focused() || *key == Key::Named(NamedKey::Tab) {
            return false;
        }
        if *key == Key::Named(NamedKey::Enter) {
            if !repeat {
                self.next_match();
            }
        } else if let Some(operation) = crate::keys::editor_key(key, text, modifiers, Edit::Commit)
        {
            let find = self.find.as_mut().unwrap();
            find.field
                .command(&mut self.ui, operation, self.clipboard.as_mut());
            if find.missed {
                find.missed = false;
                self.ui.bind_message(find.caption, tr!("Find"));
            }
        }
        true
    }
}
