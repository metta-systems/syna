use super::*;
use syna::edit::{Edit, Movement};
use syna::host::{Key, Modifiers, NamedKey};

impl Reader {
    pub fn editor_focused(&self) -> bool {
        self.view.editing() && self.ui.input().focus() == Some(self.view.root())
    }

    pub(super) fn outline_focused(&self) -> bool {
        self.ui.input().focus() == Some(self.sidebar.0)
    }

    pub(super) fn outline_index(&self) -> Option<usize> {
        let key = self.outline_cursor?;
        self.view
            .headings()
            .iter()
            .position(|&(block, _)| self.view.key(block) == key)
    }

    pub(super) fn activate_control(&mut self, owner: Entity) {
        if self
            .ui
            .world
            .get::<syna::input::Interactive>(owner)
            .is_some_and(|control| !control.enabled)
        {
            return;
        }
        let Some(Expr::Invoke(command, args)) = self
            .toolbar
            .click(owner)
            .or_else(|| self.keyed.click(owner))
        else {
            return;
        };
        match (command.as_str(), args.as_slice()) {
            ("top", []) => {
                self.view.focus(&mut self.ui);
                self.scroll(-f32::MAX);
                self.focus_visible_text();
            }
            ("toggle", []) => self.toggle(),
            ("theme", []) => self.switch_colors(),
            ("typography", []) => self.switch_type(),
            ("navigate", [Expr::Id(id)]) => {
                if let Some(index) = self
                    .view
                    .headings()
                    .iter()
                    .position(|&(block, _)| self.view.key(block) == *id)
                {
                    self.focus_heading(index);
                }
            }
            _ => unreachable!(),
        }
    }

    fn traverse(&mut self, reverse: bool) {
        if self.ui.input().focus() == Some(self.view.root())
            && self.view.step_link(&mut self.ui, reverse)
        {
            return;
        }
        self.ui
            .change_focus(|input, world| input.traverse_focus(world, reverse));
        if self.editor_focused() {
            self.view.reveal_caret(&mut self.ui);
        } else if self.ui.input().focus() == Some(self.view.root()) {
            self.view.step_link(&mut self.ui, reverse);
        }
    }

    pub fn key(&mut self, key: &Key, text: Option<&str>, modifiers: Modifiers, repeat: bool) {
        use NamedKey::*;
        if self.view.composing() || self.find_key(key, text, modifiers, repeat) {
            return;
        }
        let editing = self.view.editing();
        match key {
            Key::Named(F2) if !repeat => return self.toggle(),
            Key::Named(Escape) if editing && !repeat => return self.toggle(),
            Key::Named(Tab) => return self.traverse(modifiers.shift),
            _ => {}
        }
        if let Some(owner) = self
            .ui
            .input()
            .focus()
            .filter(|&owner| owner != self.view.root())
        {
            if self.outline_focused() {
                if let Some(index) = self.outline_index() {
                    let headings = self.view.headings();
                    let next = match key {
                        Key::Named(ArrowUp) => index.saturating_sub(1),
                        Key::Named(ArrowDown) => (index + 1).min(headings.len() - 1),
                        Key::Named(Home) => 0,
                        Key::Named(End) => headings.len() - 1,
                        Key::Named(Enter | Space) if !repeat => return self.focus_heading(index),
                        _ => return,
                    };
                    self.outline_cursor = Some(self.view.key(headings[next].0));
                }
            } else if matches!(key, Key::Named(Enter | Space)) && !repeat {
                self.activate_control(owner);
            }
            return;
        }
        if !editing && *key == Key::Named(Enter) {
            if !repeat {
                self.activate();
            }
            return;
        }
        if (editing || modifiers.shift || modifiers.control || modifiers.meta)
            && let Some(operation) = crate::keys::editor_key(key, text, modifiers, Edit::Newline)
        {
            self.edit(operation);
            return;
        }
        let Key::Named(key) = *key else { return };
        let direction = match key {
            ArrowLeft => Some(Movement::Left),
            ArrowRight => Some(Movement::Right),
            ArrowUp => Some(Movement::Up),
            ArrowDown => Some(Movement::Down),
            _ => None,
        };
        if let Some(direction) = direction
            && self.view.navigate_reading(&self.ui, direction)
        {
            return;
        }
        match key {
            ArrowUp => self.scroll(-44.),
            ArrowDown => self.scroll(44.),
            PageUp => self.page(-1.),
            Space | PageDown => self.page(1.),
            Home => self.scroll(-f32::MAX),
            End => self.scroll(f32::MAX),
            ArrowLeft => self.section(false),
            ArrowRight => self.section(true),
            _ => return,
        }
        if !editing {
            self.focus_visible_text();
        }
    }
}

#[test]
fn reading_mode_changes_arrows_but_preserves_tab_and_editor_selection() {
    for status in [
        ScreenReader::Inactive,
        ScreenReader::Unknown,
        ScreenReader::Active,
    ] {
        let mut reader = Reader::with_gender(
            format!(
                "First\n\nSecond\n\n[Link](https://example.org)\n\n{}",
                "More\n\n".repeat(20)
            ),
            "female",
        );
        reader.ui.set_screen_reader_override(Some(status));
        reader.resize(Size {
            width: 580.,
            height: 320.,
        });
        reader.frame();
        let press = |reader: &mut Reader, key, modifiers| {
            reader.key(&Key::Named(key), None, modifiers, false);
            reader.frame();
        };
        press(&mut reader, NamedKey::ArrowDown, Modifiers::default());
        assert_eq!(
            reader.offset(),
            if status == ScreenReader::Active {
                0.
            } else {
                44.
            }
        );
        press(&mut reader, NamedKey::Tab, Modifiers::default());
        press(&mut reader, NamedKey::Enter, Modifiers::default());
        assert_eq!(reader.external.as_deref(), Some("https://example.org"));
        press(&mut reader, NamedKey::F2, Modifiers::default());
        reader.edit(Command::SelectAll);
        let selection = reader.view.selection();
        assert_ne!(selection.0, selection.1);
        press(&mut reader, NamedKey::Tab, Modifiers::default());
        assert!(!reader.editor_focused());
        assert!(reader.view.caret().is_none());
        press(
            &mut reader,
            NamedKey::Tab,
            Modifiers {
                shift: true,
                ..Default::default()
            },
        );
        assert!(reader.editor_focused());
        assert_eq!(selection, reader.view.selection());
        assert!(reader.view.caret().is_some());
    }
}
