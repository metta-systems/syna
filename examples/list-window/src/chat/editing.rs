use super::*;
use syna::{
    commands::{self, Status},
    edit::{Clipboard, Edit, Editor, Lines, Operation, Outcome},
    widgets::EditorView,
};

pub struct Session {
    pub key: u64,
    pub editor: Editor,
    pub view: EditorView,
    pub dragging: bool,
    pub label: Option<Entity>,
    pub serial: u64,
}

pub(super) fn height(key: u64, width: f32, text_height: f32) -> f32 {
    54. + text_height.ceil()
        + if message(key).2.is_some() {
            photo_height(width) + 6.
        } else {
            0.
        }
}

impl Chat {
    pub(super) fn body(&self, key: u64) -> &str {
        self.overrides
            .get(&key)
            .map_or_else(|| message(key).1, String::as_str)
    }

    pub(super) fn begin_edit(&mut self, key: u64) {
        if self.session.is_some() || !self.list.contains(key) {
            return;
        }
        self.list.apply(ListAction::Select(key));
        let editor = Editor::new(self.body(key), Lines::Multiple);
        let view = EditorView::new(
            &mut self.ui.layout,
            &editor,
            16.,
            (self.size.width - 90.).max(1.),
        )
        .unwrap();
        self.edit_serial += 1;
        self.session = Some(Session {
            key,
            editor,
            view,
            label: None,
            dragging: false,
            serial: self.edit_serial,
        });
        self.reveal_caret();
    }

    pub(super) fn finish_edit(&mut self, commit: bool) {
        let Some(session) = self.session.take() else {
            return;
        };
        let key = session.key;
        if commit {
            self.overrides.insert(key, session.editor.text().into());
        }
        let text = self.body(key).to_owned();
        if let Some(label) = session.label.filter(|&label| self.ui.world.contains(label)) {
            self.ui.world.set(label, Label::TEXT, text.clone()).unwrap();
            self.ui.world.clear(label, TextStyle::DECORATIONS).unwrap();
            self.ui.world.clear(label, TextStyle::SINGLE_LINE).unwrap();
        }
        let paragraph = self
            .measure
            .paragraph(&text, 16., 1., (self.size.width - 90.).max(1.));
        self.list
            .set_height(key, height(key, self.size.width, paragraph.size.height));
        self.list.apply(ListAction::Select(key));
    }

    fn reveal_caret(&mut self) {
        if let Some(session) = &self.session {
            let caret = session.view.caret;
            self.list
                .reveal_region(session.key, 40. + caret.y, caret.size.height);
        }
    }

    pub(super) fn refresh_edit(&mut self, reveal: bool) {
        let Some(session) = &mut self.session else {
            return;
        };
        session.view = EditorView::new(
            &mut self.ui.layout,
            &session.editor,
            16.,
            (self.size.width - 90.).max(1.),
        )
        .unwrap();
        self.list.set_height(
            session.key,
            height(
                session.key,
                self.size.width,
                session.view.shape.paragraph.size.height,
            ),
        );
        if let Some(label) = session.label.filter(|&label| self.ui.world.contains(label)) {
            session
                .view
                .present(&mut self.ui, LabelHandle(label), &session.editor);
        }
        if reveal {
            self.reveal_caret()
        }
    }

    pub fn edit(&mut self, operation: Operation) -> Status {
        let target = self.list.root.0;
        commands::dispatch(self, target, operation)
    }

    pub fn compose(&mut self, text: &str, cursor: Option<(usize, usize)>, commit: bool) {
        let Some(session) = &mut self.session else {
            return;
        };
        if commit {
            session.editor.commit_ime(text);
        } else {
            session.editor.preedit(text, cursor);
        }
        self.refresh_edit(!text.is_empty());
    }

    pub fn editor_placement(&self) -> Option<syna::core::PaintGeometry> {
        self.ui.input().placement(self.session.as_ref()?.label?)
    }
    pub fn editor_local_bounds(&self) -> Option<Rect> {
        let mut size = self.editor_placement()?.source.size;
        size.width = (self.size.width - 90.).max(1.);
        Some(Rect {
            size,
            ..Default::default()
        })
    }
    #[cfg(test)]
    pub fn editor_bounds(&self) -> Option<Rect> {
        Some(
            self.editor_placement()?
                .project(self.editor_local_bounds()?),
        )
    }

    pub fn caret_bounds(&self) -> Option<Rect> {
        let placement = self.editor_placement()?;
        Some(placement.project(self.session.as_ref()?.view.caret))
    }

    pub fn edit_pointer(&mut self, point: [f32; 2], down: Option<bool>, shift: bool) {
        let Some([x, y]) = self
            .editor_placement()
            .and_then(|placement| placement.local(point))
        else {
            return;
        };
        let bounds = self.editor_local_bounds().unwrap();
        let session = self.session.as_mut().unwrap();
        if let Some(pressed) = down {
            session.dragging = pressed
                && x >= 0.
                && x < bounds.size.width
                && y >= 0.
                && y < bounds.size.height
                && self.ui.input().inside_clips(session.label.unwrap(), point);
        }
        if session.dragging {
            let scroll = session.view.decorations.scroll;
            self.edit(Command::Custom(Edit::Point {
                x: x + scroll,
                y,
                extend: shift || down.is_none(),
            }));
        }
    }
}

impl Responder<Edit> for Chat {
    fn world(&self) -> &World {
        &self.ui.world
    }
    fn status(&self, at: Entity, command: &Operation) -> Status {
        if at != self.list.root.0 {
            return Status::Unhandled;
        }
        let Some(session) = &self.session else {
            return Status::Unhandled;
        };
        if self.menu.is_some() || !self.list.contains(session.key) {
            return Status::Disabled;
        }
        session.editor.status(command)
    }
    fn execute(&mut self, _: Entity, command: Operation) {
        let Some(session) = &mut self.session else {
            return;
        };
        match session
            .editor
            .apply(command, Some(&session.view.shape), self.clipboard.as_mut())
        {
            Outcome::Commit => self.finish_edit(true),
            Outcome::Cancel => self.finish_edit(false),
            Outcome::Changed => self.refresh_edit(true),
            Outcome::ClipboardUnavailable => eprintln!("Clipboard unavailable. Draft unchanged."),
            Outcome::Unchanged => {}
        }
    }
}

// Create the native clipboard only on the first explicit clipboard command.
#[derive(Default)]
pub(super) struct SystemClipboard(Option<arboard::Clipboard>);
impl SystemClipboard {
    fn get(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.0.is_none() {
            self.0 = arboard::Clipboard::new().ok()
        }
        self.0.as_mut()
    }
}
impl Clipboard for SystemClipboard {
    fn read(&mut self) -> Option<String> {
        self.get()?.get_text().ok()
    }
    fn write(&mut self, text: &str) -> bool {
        self.get()
            .is_some_and(|clipboard| clipboard.set_text(text).is_ok())
    }
}
