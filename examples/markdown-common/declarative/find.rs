use {
    super::*,
    syna::{
        edit::Edit,
        host::{Key, Modifiers, NamedKey},
    },
    syna_text_field::TextField,
};

pub(super) struct Find {
    pub field: Entity,
    pub(super) pending_focus: bool,
}

impl Reader {
    pub fn find_focused(&self) -> bool {
        self.view
            .field()
            .is_some_and(|field| field.focused(&self.ui))
    }

    pub fn text_input_focused(&self) -> bool {
        self.find_focused() || self.editor_focused()
    }

    pub fn input_caret(&self) -> Option<Rect> {
        if self.find_focused() {
            self.view.field()?.caret(&self.ui)
        } else {
            self.view.caret()
        }
    }

    pub fn preedit(&mut self, text: String, cursor: Option<(usize, usize)>) {
        if let Some(owner) = self.ui.input().focus() {
            self.view
                .screen
                .services()
                .preedit(&mut self.ui, owner, &text, cursor);
        }
    }

    pub fn commit_ime(&mut self, text: &str) {
        if let Some(owner) = self.ui.input().focus() {
            self.view
                .screen
                .services()
                .commit_ime(&mut self.ui, owner, text);
        }
    }

    pub(super) fn field_point(&mut self, point: [f32; 2], extend: bool) -> bool {
        let Some(find) = &self.find else { return false };
        self.view
            .screen
            .services()
            .get_mut::<dyn syna::components::Editable>(&self.ui, find.field)
            .is_some_and(|field| field.point(&mut self.ui, point, extend, self.clipboard.as_mut()))
    }

    fn show_find(&mut self, open: bool) {
        self.ui.world.set_signal(self.view.open, open).unwrap();
        self.ui.world.set_signal(self.view.missed, false).unwrap();
        self.view.screen.flush(&mut self.ui).unwrap();
        self.find = self
            .view
            .screen
            .export::<TextField>("find")
            .ok()
            .map(|handle| Find {
                field: handle.entity,
                pending_focus: true,
            });
        if self.find.is_none() {
            self.view.focus(&mut self.ui);
        }
    }

    pub(super) fn layout_find(&mut self, colors: Colors) {
        if self.find.is_none() {
            return;
        }
        if let Ok(panel) = self.view.screen.export::<Absolute>("search") {
            fill(&mut self.ui, panel.entity, colors.surface);
        }
        let Ok(caption) = self.view.screen.export::<LabelHandle>("caption") else {
            return;
        };
        let missed = *self.ui.world.signal_value(self.view.missed).unwrap();
        self.ui
            .world
            .set_style(
                caption.entity,
                TextStyle::COLOR,
                if missed { colors.emphasis } else { colors.text },
            )
            .unwrap();
    }

    pub(super) fn focus_new_find(&mut self) {
        if let Some(find) = &mut self.find
            && find.pending_focus
        {
            find.pending_focus = !self.view.screen.services().focus(&mut self.ui, find.field);
        }
    }

    fn next_match(&mut self) {
        let field = self.view.field().unwrap();
        let query = field.editor().text();
        if query.is_empty() {
            return;
        }
        let start = self.view.selection().1.byte;
        let next = markdown_common::next_match(self.view.document().source(), query, start);
        self.ui
            .world
            .set_signal(self.view.missed, next.is_none())
            .unwrap();
        if let Some(offset) = next {
            let end = offset + query.len();
            self.edit(Command::Custom(Edit::Select {
                anchor: Caret::at(offset),
                focus: Caret::at(end),
            }));
            self.view
                .screen
                .services()
                .focus(&mut self.ui, self.find.as_ref().unwrap().field);
        }
    }

    pub(super) fn find_key(
        &mut self,
        key: &Key,
        text: Option<&str>,
        modifiers: Modifiers,
        repeat: bool,
    ) -> bool {
        if self
            .view
            .field()
            .is_some_and(|field| field.editor().composition().is_some())
        {
            return true;
        }
        if (modifiers.meta || modifiers.control)
            && matches!(key, Key::Character(letter) if letter.eq_ignore_ascii_case("f"))
        {
            if !repeat {
                if let Some(find) = &self.find {
                    let mut services = self.view.screen.services();
                    services.focus(&mut self.ui, find.field);
                    services.dispatch(
                        &mut self.ui,
                        find.field,
                        Command::<Edit>::SelectAll,
                        self.clipboard.as_mut(),
                    );
                } else {
                    self.show_find(true);
                }
            }
            return true;
        }
        if self.find.is_some() && *key == Key::Named(NamedKey::Escape) {
            self.show_find(false);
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
            self.view.screen.services().dispatch(
                &mut self.ui,
                self.find.as_ref().unwrap().field,
                operation,
                self.clipboard.as_mut(),
            );
            self.ui.world.set_signal(self.view.missed, false).unwrap();
        }
        true
    }
}
