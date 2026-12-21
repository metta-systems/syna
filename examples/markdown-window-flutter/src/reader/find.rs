use {
    super::*,
    syna::{
        edit::Edit,
        host::{Key, Modifiers, NamedKey},
    },
};

pub(super) struct Find {
    pending_focus: bool,
    pub(super) missed: bool,
}

impl Reader {
    pub fn find_focused(&self) -> bool {
        self.view
            .tree
            .component::<MountedField>("find")
            .is_some_and(|field| field.focused(&self.ui))
    }

    pub fn text_input_focused(&self) -> bool {
        self.find_focused() || self.editor_focused()
    }

    pub fn input_caret(&self) -> Option<Rect> {
        if self.find_focused() {
            self.view
                .tree
                .component::<MountedField>("find")?
                .caret(&self.ui)
        } else {
            self.view.caret()
        }
    }

    pub fn preedit(&mut self, text: String, cursor: Option<(usize, usize)>) {
        if let Some(field) = self.view.tree.component_mut::<MountedField>("find")
            && field.focused(&self.ui)
        {
            field.preedit(&mut self.ui, &text, cursor);
        } else if self.view.editing() {
            self.view.preedit(&mut self.ui, text, cursor);
        }
    }

    pub fn commit_ime(&mut self, text: &str) {
        if let Some(field) = self.view.tree.component_mut::<MountedField>("find")
            && field.focused(&self.ui)
        {
            field.commit_ime(&mut self.ui, text);
        } else {
            self.view.commit_ime(&mut self.ui, text);
        }
    }

    fn open_find(&mut self) {
        if let Some(field) = self.view.tree.component_mut::<MountedField>("find") {
            field.focus(&mut self.ui);
            field.command(&mut self.ui, Command::SelectAll, self.clipboard.as_mut());
            return;
        }
        self.find = Some(Find {
            pending_focus: true,
            missed: false,
        });
    }

    pub(super) fn layout_find(&mut self, colors: Colors) {
        let Some(find) = &self.find else { return };
        fill(
            &mut self.ui,
            self.view.tree.entity("find-panel").unwrap(),
            colors.surface,
        );
        self.ui
            .world
            .set_style(
                self.view.tree.entity("find-title").unwrap(),
                TextStyle::COLOR,
                if find.missed {
                    colors.emphasis
                } else {
                    colors.text
                },
            )
            .unwrap();
        let inset = if self.size.width < COMPACT_WIDTH {
            14.
        } else {
            154.
        };
        self.view
            .tree
            .component_mut::<MountedField>("find")
            .unwrap()
            .update(
                &mut self.ui,
                Size {
                    width: (self.size.width - 2. * inset - 94.).max(1.),
                    height: 30.,
                },
            );
    }

    pub(super) fn focus_new_find(&mut self) {
        if let Some(find) = &mut self.find
            && find.pending_focus
        {
            find.pending_focus = !self
                .view
                .tree
                .component_mut::<MountedField>("find")
                .unwrap()
                .focus(&mut self.ui);
        }
    }

    fn next_match(&mut self) {
        let query = self
            .view
            .tree
            .component::<MountedField>("find")
            .unwrap()
            .editor()
            .text();
        if query.is_empty() {
            return;
        }
        let next = markdown_common::next_match(
            self.view.document().source(),
            query,
            self.view.selection().1.byte,
        );
        self.find.as_mut().unwrap().missed = next.is_none();
        if let Some(offset) = next {
            let end = offset + query.len();
            self.edit(Command::Custom(Edit::Select {
                anchor: Caret::at(offset),
                focus: Caret::at(end),
            }));
            self.view
                .tree
                .component::<MountedField>("find")
                .unwrap()
                .focus(&mut self.ui);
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
            .tree
            .component::<MountedField>("find")
            .is_some_and(|field| field.editor().composition().is_some())
        {
            return true;
        }
        if (modifiers.meta || modifiers.control)
            && matches!(key, Key::Character(letter) if letter.eq_ignore_ascii_case("f"))
        {
            if !repeat {
                self.open_find();
            }
            return true;
        }
        if self.find.is_some() && *key == Key::Named(NamedKey::Escape) {
            self.find = None;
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
            self.view
                .tree
                .component_mut::<MountedField>("find")
                .unwrap()
                .command(&mut self.ui, operation, self.clipboard.as_mut());
            self.find.as_mut().unwrap().missed = false;
        }
        true
    }
}
