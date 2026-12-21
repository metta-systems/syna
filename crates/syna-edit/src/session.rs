//! Storage-independent operations for application-defined editors.
use {
    super::{Caret, Clipboard, Command, Edit, Lines, Operation, Outcome, normalized},
    alloc::{borrow::Cow, collections::VecDeque, string::String, vec::Vec},
    core::ops::Range,
    unicode_segmentation::GraphemeCursor,
};

/// Directional source selection. Offsets are UTF-8 bytes.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Selection {
    pub anchor: Caret,
    pub focus: Caret,
}

/// A source edit ready for the component's own storage and invalidation policy.
#[derive(Debug, PartialEq)]
pub enum Change {
    Select(Selection),
    Replace { range: Range<usize>, text: String },
    Copied,
    Undo,
    Redo,
}

impl Selection {
    pub fn collapsed(caret: Caret) -> Self {
        Self {
            anchor: caret,
            focus: caret,
        }
    }

    pub fn range(self) -> Range<usize> {
        self.anchor.byte.min(self.focus.byte)..self.anchor.byte.max(self.focus.byte)
    }

    /// Snap a projected caret to a whole grapheme in the direction of travel.
    pub fn point(&mut self, source: &str, mut caret: Caret, extend: bool) {
        if !source.is_char_boundary(caret.byte) {
            return;
        }
        if !boundary(source, caret.byte) {
            caret.byte = if caret.byte < self.focus.byte {
                previous_boundary(source, caret.byte)
            } else {
                next_boundary(source, caret.byte)
            };
        }
        if !extend {
            self.anchor = caret;
        }
        self.focus = caret;
    }

    pub fn valid(self, source: &str) -> bool {
        boundary(source, self.anchor.byte)
            && (self.anchor.byte == self.focus.byte || boundary(source, self.focus.byte))
    }

    /// After joining fragments, move past any newly formed grapheme.
    pub fn after_splice(source: &str, end: usize) -> Self {
        let mut selection = Self::collapsed(Caret::at(end.min(source.len())));
        let end = source.ceil_char_boundary(selection.focus.byte);
        selection.point(source, Caret::at(end), false);
        selection
    }

    /// Resolve logical commands against committed source. Map visual movement and
    /// hits to a selection with the component's layout. Gate read-only and IME
    /// input before calling. A failed cut never produces a replacement.
    /// Returns an immediate outcome when no storage action is required.
    pub fn resolve(
        self,
        source: &str,
        command: Operation,
        clipboard: &mut dyn Clipboard,
    ) -> Result<Change, Outcome> {
        use Command::*;
        if !self.valid(source) {
            return Err(Outcome::Unchanged);
        }
        let mut range = self.range();
        let text = match command {
            Custom(Edit::Select { anchor, focus }) => {
                let selection = Self { anchor, focus };
                return selection
                    .valid(source)
                    .then_some(Change::Select(selection))
                    .ok_or(Outcome::Unchanged);
            }
            SelectAll => {
                return Ok(Change::Select(Self {
                    anchor: Caret::default(),
                    focus: Caret::at(source.len()),
                }));
            }
            Undo => return Ok(Change::Undo),
            Redo => return Ok(Change::Redo),
            Custom(Edit::Commit) => return Err(Outcome::Commit),
            Custom(Edit::Cancel) => return Err(Outcome::Cancel),
            Custom(Edit::SetValue(value)) => {
                range = 0..source.len();
                value
            }
            Custom(Edit::Insert(value)) => value,
            Custom(Edit::Newline) => String::from("\n"),
            Delete | Custom(Edit::Backspace) => {
                if range.is_empty() {
                    if command == Delete {
                        range.end = next_boundary(source, range.end);
                    } else {
                        range.start = previous_boundary(source, range.start);
                    }
                }
                String::new()
            }
            Copy | Cut => {
                if range.is_empty() {
                    return Err(Outcome::Unchanged);
                }
                if !clipboard.write(&source[range.clone()]) {
                    return Err(Outcome::ClipboardUnavailable);
                }
                if command == Copy {
                    return Ok(Change::Copied);
                }
                String::new()
            }
            Paste => clipboard.read().ok_or(Outcome::ClipboardUnavailable)?,
            Save | Custom(Edit::Move { .. } | Edit::Point { .. }) => {
                return Err(Outcome::Unchanged);
            }
        };
        Ok(Change::Replace { range, text })
    }
}

fn boundary(source: &str, byte: usize) -> bool {
    source.is_char_boundary(byte)
        && GraphemeCursor::new(byte, source.len(), true).is_boundary(source, 0) == Ok(true)
}

/// Move by one extended grapheme from a UTF-8 character boundary.
pub fn previous_boundary(source: &str, byte: usize) -> usize {
    if !source.is_char_boundary(byte) {
        return 0;
    }
    GraphemeCursor::new(byte, source.len(), true)
        .prev_boundary(source, 0)
        .ok()
        .flatten()
        .unwrap_or(0)
}

pub fn next_boundary(source: &str, byte: usize) -> usize {
    if !source.is_char_boundary(byte) {
        return source.len();
    }
    GraphemeCursor::new(byte, source.len(), true)
        .next_boundary(source, 0)
        .ok()
        .flatten()
        .unwrap_or(source.len())
}

/// Bounded undo units. Include selection and derived storage metadata in T.
pub struct History<T> {
    undo: VecDeque<T>,
    redo: Vec<T>,
}

impl<T> Default for History<T> {
    fn default() -> Self {
        Self {
            undo: VecDeque::new(),
            redo: Vec::new(),
        }
    }
}

impl<T> History<T> {
    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    pub fn record(&mut self, snapshot: T) {
        if self.undo.len() == 100 {
            self.undo.pop_front();
        }
        self.undo.push_back(snapshot);
        self.redo.clear();
    }

    pub fn undo(&mut self, current: &mut T) -> bool {
        let Some(previous) = self.undo.pop_back() else {
            return false;
        };
        self.redo.push(core::mem::replace(current, previous));
        true
    }

    pub fn redo(&mut self, current: &mut T) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push_back(core::mem::replace(current, next));
        true
    }
}

/// Transient IME replacement. The source and history remain unchanged until commit.
pub struct Composition {
    pub text: String,
    pub cursor: Option<Selection>,
    pub range: Range<usize>,
}

impl Composition {
    /// Pass None for verbatim document input or a field's line policy.
    pub fn new(
        selection: Selection,
        text: &str,
        cursor: Option<(usize, usize)>,
        lines: Option<Lines>,
    ) -> Option<Self> {
        if text.is_empty() {
            return None;
        }
        let start = selection.range().start;
        let normalize = |value| match lines {
            Some(lines) => normalized(value, lines),
            None => Cow::Borrowed(value),
        };
        let cursor = cursor
            .filter(|&(start, end)| text.is_char_boundary(start) && text.is_char_boundary(end))
            .map(|(anchor, focus)| {
                let at = |offset| Caret::at(start + normalize(&text[..offset]).len());
                Selection {
                    anchor: at(anchor),
                    focus: at(focus),
                }
            });
        let text = normalize(text).into_owned();
        Some(Self {
            range: start..start + text.len(),
            text,
            cursor,
        })
    }
}

#[test]
fn history_evicts_oldest_unit_and_invalidates_redo_on_branch() {
    let mut history = History::default();
    for revision in 0..105 {
        history.record(revision);
    }
    let mut current = 105;
    for revision in (5..105).rev() {
        assert!(history.undo(&mut current));
        assert_eq!(current, revision);
    }
    assert!(!history.undo(&mut current));
    assert!(history.redo(&mut current));
    assert_eq!(current, 6);
    history.record(current);
    assert!(!history.redo(&mut current));
}

#[test]
fn a_joined_cluster_snaps_forward_after_splicing_and_backward_on_leftward_hits() {
    let text = "a👩‍💻b";
    let middle = "a👩".len();
    let mut selection = Selection::after_splice(text, middle);
    assert_eq!(selection.focus.byte, text.len() - 1);
    selection.point(text, Caret::at(middle), true);
    assert_eq!(selection.range(), 1..text.len() - 1);
    assert!(selection.valid(text));
    assert!(!Selection::collapsed(Caret::at(usize::MAX)).valid(text));
}
