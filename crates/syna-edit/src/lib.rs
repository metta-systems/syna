//! Portable editing sessions. Applications map gestures and keys to operations.
//! The owner decides how to persist a commit or discard a cancelled draft.
#![no_std]
extern crate alloc;

mod session;

use {
    alloc::{borrow::Cow, string::String},
    core::ops::Range,
};
pub use {
    session::*,
    syna_commands::{Command, Status},
    syna_text::{Caret, Movement, Shaped},
    unicode_segmentation::UnicodeSegmentation,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lines {
    Single,
    Multiple,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Edit {
    Insert(String),
    Newline,
    Backspace,
    Select { anchor: Caret, focus: Caret },
    Move { direction: Movement, extend: bool },
    Point { x: f32, y: f32, extend: bool },
    SetValue(String),
    Commit,
    Cancel,
}

pub type Operation = Command<Edit>;

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Unchanged,
    Changed,
    Commit,
    Cancel,
    ClipboardUnavailable,
}

/// Return false on a failed write so Cut can preserve the selection.
pub trait Clipboard {
    fn read(&mut self) -> Option<String>;
    fn write(&mut self, text: &str) -> bool;
}

#[derive(Clone)]
struct Draft {
    text: String,
    selection: Selection,
}

struct Preedit {
    display: String,
    composition: Composition,
}

pub struct Editor {
    lines: Lines,
    draft: Draft,
    history: History<Draft>,
    preedit: Option<Preedit>,
}

fn normalized(text: &str, lines: Lines) -> Cow<'_, str> {
    if text.contains(['\n', '\r', '\u{2028}', '\u{2029}']) {
        let separator = if lines == Lines::Single { " " } else { "\n" };
        Cow::Owned(
            text.replace("\r\n", "\n")
                .replace(['\r', '\n', '\u{2028}', '\u{2029}'], separator),
        )
    } else {
        Cow::Borrowed(text)
    }
}

impl Editor {
    pub fn new(text: &str, lines: Lines) -> Self {
        let text = normalized(text, lines).into_owned();
        let focus = Caret::at(text.len());
        Self {
            lines,
            draft: Draft {
                text,
                selection: Selection::collapsed(focus),
            },
            history: History::default(),
            preedit: None,
        }
    }

    pub fn lines(&self) -> Lines {
        self.lines
    }

    pub fn text(&self) -> &str {
        &self.draft.text
    }

    pub fn selection(&self) -> (Caret, Caret) {
        (self.draft.selection.anchor, self.draft.selection.focus)
    }

    pub fn display(&self) -> &str {
        self.preedit
            .as_ref()
            .map_or(self.text(), |ime| ime.display.as_str())
    }

    pub fn display_selection(&self) -> Option<(Caret, Caret)> {
        match &self.preedit {
            Some(ime) => ime
                .composition
                .cursor
                .map(|cursor| (cursor.anchor, cursor.focus)),
            None => Some(self.selection()),
        }
    }

    pub fn composition(&self) -> Option<Range<usize>> {
        self.preedit
            .as_ref()
            .map(|ime| ime.composition.range.clone())
    }

    /// Preedit offsets are UTF-8 bytes relative to the composing string.
    /// Empty preedit clears only the preview, including immediately before an IME commit.
    pub fn preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        let selection = self.draft.selection;
        self.preedit =
            Composition::new(selection, text, cursor, Some(self.lines)).map(|composition| {
                let mut display = self.draft.text.clone();
                display.replace_range(selection.range(), &composition.text);
                Preedit {
                    display,
                    composition,
                }
            });
    }

    pub fn commit_ime(&mut self, text: &str) -> Outcome {
        self.preedit = None;
        if text.is_empty() {
            return Outcome::Unchanged;
        }
        self.replace(self.draft.selection.range(), text)
    }

    pub fn status(&self, command: &Operation) -> Status {
        use Command::*;
        let selected = !self.draft.selection.range().is_empty();
        let enabled = match command {
            Save => return Status::Unhandled,
            Cut | Copy => selected,
            Undo => self.history.can_undo(),
            Redo => self.history.can_redo(),
            Delete => selected || self.draft.selection.focus.byte < self.text().len(),
            Custom(Edit::Backspace) => selected || self.draft.selection.focus.byte > 0,
            Custom(Edit::Newline) => self.lines == Lines::Multiple,
            Custom(Edit::Select { anchor, focus }) => Selection {
                anchor: *anchor,
                focus: *focus,
            }
            .valid(self.text()),
            _ => true,
        };
        if enabled && self.preedit.is_none() {
            Status::Enabled
        } else {
            Status::Disabled
        }
    }

    fn select(&mut self, anchor: Caret, focus: Caret) -> Outcome {
        if self.selection() == (anchor, focus) {
            return Outcome::Unchanged;
        }
        self.draft.selection.anchor = anchor;
        self.draft.selection.focus = focus;
        Outcome::Changed
    }

    fn replace(&mut self, range: Range<usize>, text: &str) -> Outcome {
        let text = normalized(text, self.lines);
        let end = range.start + text.len();
        if self.text()[range.clone()] == text {
            return self.select(Caret::at(end), Caret::at(end));
        }
        self.history.record(self.draft.clone());
        self.draft.text.replace_range(range, &text);
        self.draft.selection = Selection::after_splice(self.text(), end);
        Outcome::Changed
    }

    /// Supply the current shaped display for visual movement and pointer commands.
    pub fn apply(
        &mut self,
        command: Operation,
        shape: Option<&Shaped>,
        clipboard: &mut dyn Clipboard,
    ) -> Outcome {
        use Command::*;
        if self.status(&command) != Status::Enabled {
            return Outcome::Unchanged;
        }
        if matches!(command, Custom(Edit::Move { .. } | Edit::Point { .. })) {
            let Some(shape) = shape else {
                return Outcome::Unchanged;
            };
            let (anchor, focus) = self.selection();
            let (next, extend) = match command {
                Custom(Edit::Move { direction, extend }) => {
                    (shape.navigate(anchor, focus, direction, extend), extend)
                }
                Custom(Edit::Point { x, y, extend }) => (shape.hit(x, y), extend),
                _ => unreachable!(),
            };
            let mut selection = self.draft.selection;
            selection.point(self.text(), next, extend);
            return self.select(selection.anchor, selection.focus);
        }
        match self
            .draft
            .selection
            .resolve(self.text(), command, clipboard)
        {
            Err(outcome) => outcome,
            Ok(Change::Select(selection)) => self.select(selection.anchor, selection.focus),
            Ok(Change::Replace { range, text }) => self.replace(range, &text),
            Ok(Change::Undo) => {
                self.history.undo(&mut self.draft);
                Outcome::Changed
            }
            Ok(Change::Redo) => {
                self.history.redo(&mut self.draft);
                Outcome::Changed
            }
            Ok(Change::Copied) => Outcome::Unchanged,
        }
    }
}

#[cfg(test)]
mod tests {
    use {super::*, Command::*};

    #[derive(Default)]
    struct Memory(Option<String>);

    impl Clipboard for Memory {
        fn read(&mut self) -> Option<String> {
            self.0.clone()
        }

        fn write(&mut self, value: &str) -> bool {
            if self.0.is_none() {
                return false;
            }
            self.0 = Some(value.into());
            true
        }
    }

    #[test]
    fn line_policy_applies_to_typing_paste_and_composition() {
        let mut single = Editor::new("one", Lines::Single);
        let mut multi = Editor::new("one", Lines::Multiple);
        let mut clipboard = Memory(Some("two\r\nthree".into()));
        let newline = Custom(Edit::Newline);
        assert_eq!(single.status(&newline), Status::Disabled);
        assert_eq!(multi.status(&newline), Status::Enabled);
        for editor in [&mut single, &mut multi] {
            editor.apply(newline.clone(), None, &mut clipboard);
            editor.apply(Paste, None, &mut clipboard);
            editor.commit_ime("\nfour");
            assert_eq!(
                editor.apply(Custom(Edit::Commit), None, &mut clipboard),
                Outcome::Commit
            );
        }
        assert_eq!(single.text(), "onetwo three four");
        assert_eq!(multi.text(), "one\ntwo\nthree\nfour");
    }

    #[test]
    fn graphemes_and_failed_cut_preserve_valid_selection() {
        let mut editor = Editor::new("e\u{301}👩‍💻", Lines::Multiple);
        let mut clipboard = Memory::default();
        editor.apply(Custom(Edit::Backspace), None, &mut clipboard);
        assert_eq!(editor.text(), "e\u{301}");
        assert_eq!(
            editor.status(&Custom(Edit::Select {
                anchor: Caret::at(1),
                focus: Caret::at(1)
            })),
            Status::Disabled
        );
        editor.apply(SelectAll, None, &mut clipboard);
        assert_eq!(
            editor.apply(Cut, None, &mut clipboard),
            Outcome::ClipboardUnavailable
        );
        assert_eq!(editor.text(), "e\u{301}");
        clipboard.0 = Some(String::new());
        editor.apply(Cut, None, &mut clipboard);
        assert_eq!(editor.text(), "");
        editor.apply(Paste, None, &mut clipboard);
        assert_eq!(editor.text(), "e\u{301}");
    }

    #[test]
    fn preedit_is_transient_and_commit_is_one_undo_unit() {
        let mut editor = Editor::new("original", Lines::Multiple);
        let mut clipboard = Memory::default();
        editor.apply(SelectAll, None, &mut clipboard);
        editor.preedit("a", Some((1, 1)));
        editor.preedit("あ", Some((3, 3)));
        assert_eq!(editor.text(), "original");
        assert_eq!(editor.display(), "あ");
        assert_eq!(editor.status(&Custom(Edit::Commit)), Status::Disabled);
        editor.preedit("", None);
        assert_eq!(editor.display(), "original");
        editor.commit_ime("あ");
        assert_eq!(editor.text(), "あ");
        editor.apply(Undo, None, &mut clipboard);
        assert_eq!(editor.text(), "original");
        assert_eq!(editor.status(&Undo), Status::Disabled);
        editor.apply(Redo, None, &mut clipboard);
        assert_eq!(editor.text(), "あ");
    }
}
