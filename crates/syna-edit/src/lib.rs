//! Portable editing sessions. Applications map gestures and keys to operations.
//! The owner decides how to persist a commit or discard a cancelled draft.
#![no_std]
extern crate alloc;
use alloc::{borrow::Cow, collections::VecDeque, string::String};
use core::ops::Range;
pub use syna_commands::{Command, Status};
pub use syna_text::{Caret, Movement, Shaped};
pub use unicode_segmentation::UnicodeSegmentation;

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
    anchor: Caret,
    focus: Caret,
}
impl Draft {
    fn range(&self) -> Range<usize> {
        self.anchor.byte.min(self.focus.byte)..self.anchor.byte.max(self.focus.byte)
    }
}
struct Preedit {
    display: String,
    range: Range<usize>,
    cursor: Option<(Caret, Caret)>,
}

pub struct Editor {
    lines: Lines,
    draft: Draft,
    undo: VecDeque<Draft>,
    redo: VecDeque<Draft>,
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
                anchor: focus,
                focus,
            },
            undo: VecDeque::new(),
            redo: VecDeque::new(),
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
        (self.draft.anchor, self.draft.focus)
    }
    pub fn display(&self) -> &str {
        self.preedit
            .as_ref()
            .map_or(self.text(), |ime| ime.display.as_str())
    }
    pub fn display_selection(&self) -> Option<(Caret, Caret)> {
        match &self.preedit {
            Some(ime) => ime.cursor,
            None => Some(self.selection()),
        }
    }
    pub fn composition(&self) -> Option<Range<usize>> {
        self.preedit.as_ref().map(|ime| ime.range.clone())
    }

    /// Preedit offsets are UTF-8 bytes relative to the composing string.
    /// Empty preedit clears only the preview, including immediately before an IME commit.
    pub fn preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        if text.is_empty() {
            self.preedit = None;
            return;
        }
        let mut display = String::from(self.text());
        let range = self.draft.range();
        let preview = normalized(text, self.lines);
        let cursor = cursor
            .filter(|&(start, end)| text.is_char_boundary(start) && text.is_char_boundary(end))
            .map(|(start, end)| {
                let at =
                    |offset| Caret::at(range.start + normalized(&text[..offset], self.lines).len());
                (at(start), at(end))
            });
        display.replace_range(range.clone(), &preview);
        self.preedit = Some(Preedit {
            display,
            range: range.start..range.start + preview.len(),
            cursor,
        });
    }
    pub fn commit_ime(&mut self, text: &str) -> Outcome {
        self.preedit = None;
        if text.is_empty() {
            return Outcome::Unchanged;
        }
        self.replace(self.draft.range(), text)
    }

    pub fn status(&self, command: &Operation) -> Status {
        use Command::*;
        let selected = !self.draft.range().is_empty();
        let enabled = match command {
            Save => return Status::Unhandled,
            Cut | Copy => selected,
            Undo => !self.undo.is_empty(),
            Redo => !self.redo.is_empty(),
            Delete => selected || self.draft.focus.byte < self.text().len(),
            Custom(Edit::Backspace) => selected || self.draft.focus.byte > 0,
            Custom(Edit::Newline) => self.lines == Lines::Multiple,
            Custom(Edit::Select { anchor, focus }) => {
                [anchor.byte, focus.byte].into_iter().all(|index| {
                    index == self.text().len()
                        || self
                            .text()
                            .grapheme_indices(true)
                            .any(|(start, _)| start == index)
                })
            }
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
        self.draft.anchor = anchor;
        self.draft.focus = focus;
        Outcome::Changed
    }

    fn replace(&mut self, range: Range<usize>, text: &str) -> Outcome {
        let text = normalized(text, self.lines);
        let end = range.start + text.len();
        if self.text()[range.clone()] == text {
            return self.select(Caret::at(end), Caret::at(end));
        }
        // Retain a bounded history for short, inline edits.
        if self.undo.len() == 100 {
            self.undo.pop_front();
        }
        self.undo.push_back(self.draft.clone());
        self.redo.clear();
        self.draft.text.replace_range(range, &text);
        // Joining two fragments can create a new grapheme across the splice.
        let end = self
            .text()
            .grapheme_indices(true)
            .map(|(start, _)| start)
            .find(|&start| start >= end)
            .unwrap_or(self.text().len());
        self.select(Caret::at(end), Caret::at(end));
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
        let mut range = self.draft.range();
        match command {
            Save => Outcome::Unchanged,
            Custom(Edit::Commit) => Outcome::Commit,
            Custom(Edit::Cancel) => Outcome::Cancel,
            Custom(Edit::SetValue(value)) => self.replace(0..self.text().len(), &value),
            Custom(Edit::Insert(text)) => self.replace(range, &text),
            Custom(Edit::Newline) => self.replace(range, "\n"),
            Custom(Edit::Select { anchor, focus }) => self.select(anchor, focus),
            Custom(Edit::Move { .. } | Edit::Point { .. }) => {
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
                if !self.text().is_char_boundary(next.byte) {
                    return Outcome::Unchanged;
                }
                let mut boundaries = self.text().grapheme_indices(true).map(|(index, _)| index);
                let byte = if next.byte < focus.byte {
                    boundaries.rfind(|&index| index <= next.byte).unwrap_or(0)
                } else {
                    boundaries
                        .find(|&index| index >= next.byte)
                        .unwrap_or(self.text().len())
                };
                let next = Caret { byte, ..next };
                self.select(if extend { anchor } else { next }, next)
            }
            SelectAll => self.select(Caret::at(0), Caret::at(self.text().len())),
            Custom(Edit::Backspace) | Delete => {
                if range.is_empty() {
                    if command == Delete {
                        range.end += self.text()[range.start..]
                            .graphemes(true)
                            .next()
                            .unwrap()
                            .len();
                    } else {
                        range.start = self.text()[..range.end]
                            .grapheme_indices(true)
                            .next_back()
                            .unwrap()
                            .0;
                    }
                }
                self.replace(range, "")
            }
            Undo | Redo => {
                let (source, destination) = if command == Undo {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                destination.push_back(core::mem::replace(
                    &mut self.draft,
                    source.pop_back().unwrap(),
                ));
                Outcome::Changed
            }
            Copy | Cut => {
                if !clipboard.write(&self.text()[range.clone()]) {
                    return Outcome::ClipboardUnavailable;
                }
                if command == Cut {
                    self.replace(range, "")
                } else {
                    Outcome::Unchanged
                }
            }
            Paste => match clipboard.read() {
                Some(text) => self.replace(range, &text),
                None => Outcome::ClipboardUnavailable,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Command::*;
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
