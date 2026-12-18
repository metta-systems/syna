use super::*;
use ropey::Rope;
use syna::edit::{Clipboard, Edit, Movement, Operation, UnicodeSegmentation};

#[derive(Clone)]
pub(super) struct Snapshot {
    rope: Rope,
    words: usize,
    anchor: Caret,
    focus: Caret,
}
impl Snapshot {
    pub(super) fn new(source: &str) -> Self {
        Self {
            rope: Rope::from_str(source),
            words: source.unicode_words().count(),
            anchor: Caret::default(),
            focus: Caret::default(),
        }
    }
    pub(super) fn range(&self) -> Range<usize> {
        self.anchor.byte.min(self.focus.byte)..self.anchor.byte.max(self.focus.byte)
    }
    fn point(&mut self, caret: Caret, extend: bool) {
        if !extend {
            self.anchor = caret;
        }
        self.focus = caret;
    }
}

impl MarkdownView {
    /// Committed UTF-8 bytes. Ropey snapshots share unchanged chunks.
    pub fn source(&self) -> &Rope {
        &self.state.rope
    }
    /// Unicode words in committed Markdown source, excluding IME preedit.
    pub fn word_count(&self) -> usize {
        self.state.words
    }
    pub fn editing(&self) -> bool {
        self.editing
    }
    pub fn composing(&self) -> bool {
        self.composition.is_some()
    }
    pub fn selection(&self) -> (Caret, Caret) {
        (self.state.anchor, self.state.focus)
    }
    pub fn display_selection(&self) -> (Caret, Caret) {
        if let Some((_, cursor)) = &self.composition {
            let caret = Caret::at(self.state.range().start + cursor);
            (caret, caret)
        } else {
            self.selection()
        }
    }
    pub fn focus(&self, ui: &mut Ui) -> bool {
        ui.change_focus(|input, world| input.focus_entity(world, self.root()))
    }
    pub fn set_editing(&mut self, ui: &mut Ui, editing: bool) {
        if editing == self.editing {
            return;
        }
        self.editing = editing;
        self.composition = None;
        self.reading_focus = None;
        self.semantic_revision += 1;
        self.link = None;
        self.focus(ui);
        self.refresh(ui, false);
    }
    pub(super) fn refresh(&mut self, ui: &mut Ui, reveal: bool) {
        let mut source = self.state.rope.to_string();
        if let Some((preedit, _)) = &self.composition {
            source.replace_range(self.state.range(), preedit);
        }
        let mut parsed = Document::parse(source);
        if self.editing {
            projection::reveal(&mut parsed, self.display_selection().1.byte);
        }
        self.reconcile(ui, parsed);
        if reveal {
            self.reveal_caret(ui);
        }
    }
    /// Reveal the saved insertion point when keyboard focus returns to the editor.
    pub fn reveal_caret(&mut self, ui: &mut Ui) {
        let index = projection::active(&self.document, self.display_selection().1.byte);
        let Some(block) = self.document.blocks.get(index) else {
            return;
        };
        if self.viewport.width == 0. {
            return;
        }
        let caret = self
            .style
            .shape(ui, block, self.viewport)
            .caret(self.selection_in(index).1);
        let padding = self.style.block(&block.kind, self.viewport.width).0.padding;
        self.list
            .reveal_region(self.keys[index], padding.top + caret.y, caret.size.height);
    }
    fn splice(&mut self, ui: &mut Ui, range: Range<usize>, text: &str) {
        if range.is_empty() && text.is_empty() {
            return;
        }
        if self.undo.len() == 100 {
            self.undo.pop_front();
        }
        self.undo.push_back(self.state.clone());
        self.redo.clear();
        let collapsed = self.state.range().is_empty();
        let rope = &mut self.state.rope;
        // Words cannot cross line breaks. Recount only the affected lines,
        // including both sides of any join. Undo restores the cached total.
        let first = rope.line_to_byte(rope.byte_to_line(range.start));
        let end = rope.line_to_byte(rope.byte_to_line(range.end) + 1);
        let count = |rope: &Rope, end| {
            let lines = alloc::borrow::Cow::<str>::from(rope.byte_slice(first..end));
            lines.unicode_words().count()
        };
        let removed = count(rope, end);
        let start = rope.byte_to_char(range.start);
        rope.remove(start..rope.byte_to_char(range.end));
        rope.insert(start, text);
        self.state.words = self.state.words - removed + count(rope, end - range.len() + text.len());
        self.state.point(Caret::at(range.start + text.len()), false);
        let index = projection::active(&self.document, range.start);
        if collapsed && self.document.edit_prose(index, range, text) {
            let block = &self.document.blocks[index];
            let key = self.keys[index];
            if let Some(row) = self.list.mounted(key) {
                let entity = ui.world.children(row).next().unwrap();
                ui.world
                    .set(entity, Label::TEXT, block.text.clone())
                    .unwrap();
                ui.world
                    .set(entity, TextStyle::SPANS, styles(block))
                    .unwrap();
            }
            let height = self.style.height(ui, block, self.viewport);
            let delta = f64::from(height - self.heights[index]);
            self.heights[index] = height;
            self.list.set_height(key, height);
            for (heading, offset) in &mut self.headings {
                if *heading > index {
                    *offset += delta;
                }
            }
            self.reveal_caret(ui);
        } else {
            self.refresh(ui, true);
        }
    }
    pub fn preedit(&mut self, ui: &mut Ui, text: String, cursor: Option<(usize, usize)>) {
        if !self.editing || ui.input().focus() != Some(self.root()) {
            return;
        }
        let end = cursor.map_or(text.len(), |(_, end)| end);
        if !text.is_char_boundary(end) {
            return;
        }
        self.composition = (!text.is_empty()).then_some((text, end));
        self.refresh(ui, true);
    }
    pub fn commit_ime(&mut self, ui: &mut Ui, text: &str) {
        if !self.editing || ui.input().focus() != Some(self.root()) {
            return;
        }
        if self.composition.take().is_some() {
            self.refresh(ui, false);
        }
        if text.is_empty() {
            self.refresh(ui, true);
        } else {
            self.splice(ui, self.state.range(), text);
        }
    }
    fn previous(&self, byte: usize) -> usize {
        self.document.source()[..byte]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(index, _)| index)
    }
    fn next(&self, byte: usize) -> usize {
        byte + self.document.source()[byte..]
            .graphemes(true)
            .next()
            .map_or(0, str::len)
    }
    fn moved(&self, ui: &mut Ui, direction: Movement, extend: bool) -> Caret {
        let byte = self.state.focus.byte;
        let index = projection::active(&self.document, byte);
        let Some(block) = self.document.blocks.get(index) else {
            return Caret::default();
        };
        let (anchor, focus) = self.selection_in(index);
        let shaped = self.style.shape(ui, block, self.viewport);
        let result = shaped.navigate(anchor, focus, direction, extend);
        let mapped = projection::source(block, result.byte, result.upstream);
        if mapped != byte && result.byte != focus.byte {
            return Caret {
                byte: mapped,
                ..result
            };
        }
        let backward = matches!(
            direction,
            Movement::Left | Movement::Up | Movement::WordLeft
        );
        if matches!(direction, Movement::LineStart | Movement::LineEnd) {
            return Caret::at(mapped);
        }
        if self.editing && matches!(direction, Movement::Left | Movement::Right) {
            return Caret::at(if backward {
                self.previous(byte)
            } else {
                self.next(byte)
            });
        }
        let adjacent = if backward {
            index.checked_sub(1)
        } else {
            Some(index + 1)
        };
        if let Some(other) = adjacent.and_then(|index| self.document.blocks.get(index)) {
            let position = if matches!(direction, Movement::Up | Movement::Down) {
                let target = self.style.shape(ui, other, self.viewport);
                target
                    .hit(
                        shaped.caret(focus).x,
                        if backward { target.height() } else { 0. },
                    )
                    .byte
            } else if backward {
                other.text.len()
            } else {
                0
            };
            return Caret::at(projection::source(other, position, backward));
        }
        self.state.focus
    }
    fn copied(&self) -> String {
        let range = self.state.range();
        if self.editing {
            return self.document.source()[range].to_owned();
        }
        self.document
            .blocks
            .iter()
            .filter(|block| block.source.start < range.end && block.source.end > range.start)
            .map(|block| {
                let start = if range.start <= block.source.start {
                    0
                } else {
                    projection::display(block, range.start)
                };
                &block.text[start..projection::display(block, range.end)]
            })
            .collect::<Vec<_>>()
            .join("\n")
    }
    /// Route an editor operation only to the focused mount. Failed clipboard
    /// writes leave both the selected source and history untouched.
    pub fn command(
        &mut self,
        ui: &mut Ui,
        command: Operation,
        clipboard: &mut dyn Clipboard,
    ) -> bool {
        if ui.input().focus() != Some(self.root())
            || !ui.world.contains(self.root())
            || self.composing()
        {
            return false;
        }
        self.reading_focus = None;
        self.semantic_revision += 1;
        self.link = None;
        let mut range = self.state.range();
        match command {
            Command::Copy | Command::Cut if !range.is_empty() => {
                if command == Command::Cut && !self.editing || !clipboard.write(&self.copied()) {
                    return false;
                }
                if command == Command::Cut {
                    self.splice(ui, range, "");
                }
                return true;
            }
            Command::SelectAll => {
                self.state.anchor = Caret::default();
                self.state.focus = Caret::at(self.state.rope.len_bytes());
            }
            Command::Custom(Edit::Select { anchor, focus }) => {
                if [anchor, focus]
                    .iter()
                    .any(|caret| !self.document.source().is_char_boundary(caret.byte))
                {
                    return false;
                }
                self.state.anchor = anchor;
                self.state.focus = focus;
            }
            Command::Custom(Edit::Move { direction, extend }) => {
                self.state.point(self.moved(ui, direction, extend), extend)
            }
            Command::Undo if self.editing => {
                let Some(previous) = self.undo.pop_back() else {
                    return false;
                };
                self.redo
                    .push(core::mem::replace(&mut self.state, previous));
            }
            Command::Redo if self.editing => {
                let Some(next) = self.redo.pop() else {
                    return false;
                };
                self.undo
                    .push_back(core::mem::replace(&mut self.state, next));
            }
            _ if !self.editing => return false,
            command => {
                let text = match command {
                    Command::Paste => {
                        let Some(text) = clipboard.read() else {
                            return false;
                        };
                        text
                    }
                    Command::Custom(Edit::Insert(text)) => text,
                    Command::Custom(Edit::Newline) => {
                        if self.document.source().contains("\r\n") {
                            "\r\n".into()
                        } else {
                            "\n".into()
                        }
                    }
                    Command::Delete => {
                        if range.is_empty() {
                            range.end = self.next(range.end);
                        }
                        String::new()
                    }
                    Command::Custom(Edit::Backspace) => {
                        if range.is_empty() {
                            range.start = self.previous(range.start);
                        }
                        String::new()
                    }
                    _ => return false,
                };
                self.splice(ui, range, &text);
                return true;
            }
        }
        if self.editing {
            self.refresh(ui, true);
        } else {
            self.reveal_caret(ui);
        }
        true
    }
    pub fn position(&self, index: usize, byte: usize) -> Option<Caret> {
        let block = self.document.blocks.get(index)?;
        block
            .text
            .is_char_boundary(byte)
            .then(|| Caret::at(projection::source(block, byte, false)))
    }
    /// Pointer coordinates are relative to the document viewport.
    pub fn point(&mut self, ui: &mut Ui, point: [f32; 2], extend: bool) {
        if self.composing() {
            return;
        }
        let Some(key) = self.list.key_at(point) else {
            return;
        };
        self.focus(ui);
        let index = self.indices[&key];
        let block = &self.document.blocks[index];
        let padding = self.style.block(&block.kind, self.viewport.width).0.padding;
        let shaped = self.style.shape(ui, block, self.viewport);
        let x = point[0] - padding.left;
        let y = point[1] - self.list.row_top(key).unwrap() as f32 - padding.top;
        let hit = shaped.hit(x, y);
        self.state.point(
            Caret {
                byte: projection::source(block, hit.byte, hit.upstream),
                ..hit
            },
            extend,
        );
        self.reading_focus = None;
        self.semantic_revision += 1;
        self.link = None;
        if self.editing {
            self.refresh(ui, false);
        } else if !extend {
            self.link = block
                .inline
                .iter()
                .find(|inline| {
                    matches!(inline.kind, InlineKind::Link(_))
                        && shaped
                            .selection(
                                Caret::at(inline.display.start),
                                Caret::at(inline.display.end),
                            )
                            .iter()
                            .any(|rect| {
                                x >= rect.x
                                    && x < rect.x + rect.size.width
                                    && y >= rect.y
                                    && y < rect.y + rect.size.height
                            })
                })
                .map(|inline| inline.source.clone());
        }
    }
    pub fn focus_link(&mut self, ui: &mut Ui, reverse: bool) -> bool {
        self.move_link(ui, reverse, true)
    }

    /// Leave the link sequence at either end so the host can traverse other controls.
    pub fn step_link(&mut self, ui: &mut Ui, reverse: bool) -> bool {
        self.move_link(ui, reverse, false)
    }

    fn move_link(&mut self, ui: &mut Ui, reverse: bool, wrap: bool) -> bool {
        if self.editing {
            return false;
        }
        self.reading_focus = None;
        let mut links = self
            .document
            .blocks
            .iter()
            .enumerate()
            .flat_map(|(index, block)| {
                block.inline.iter().filter_map(move |inline| {
                    matches!(inline.kind, InlineKind::Link(_)).then_some((index, inline))
                })
            });
        let next = if reverse {
            links
                .clone()
                .rev()
                .find(|(_, link)| {
                    self.link
                        .as_ref()
                        .is_none_or(|current| link.source.start < current.start)
                })
                .or_else(|| if wrap { links.next_back() } else { None })
        } else {
            links
                .clone()
                .find(|(_, link)| {
                    self.link
                        .as_ref()
                        .is_none_or(|current| link.source.start > current.start)
                })
                .or_else(|| if wrap { links.next() } else { None })
        };
        let Some((index, inline)) = next else {
            self.link = None;
            return false;
        };
        self.link = Some(inline.source.clone());
        let block = &self.document.blocks[index];
        let caret = self
            .style
            .shape(ui, block, self.viewport)
            .caret(Caret::at(inline.display.start));
        let padding = self.style.block(&block.kind, self.viewport.width).0.padding;
        self.list
            .reveal_region(self.keys[index], padding.top + caret.y, caret.size.height);
        true
    }
    pub fn select_link(&mut self, index: usize, inline: usize) -> bool {
        if self.editing {
            return false;
        }
        let Some(link) = self
            .document
            .blocks
            .get(index)
            .and_then(|block| block.inline.get(inline))
        else {
            return false;
        };
        if !matches!(link.kind, InlineKind::Link(_)) {
            return false;
        }
        self.reading_focus = None;
        self.link = Some(link.source.clone());
        true
    }
    pub fn focused_link(&self) -> Option<&Range<usize>> {
        self.link.as_ref()
    }
    pub fn destination(&self) -> Option<&str> {
        let range = self.link.as_ref()?;
        self.document.blocks[projection::active(&self.document, range.start)]
            .inline
            .iter()
            .find_map(|inline| match &inline.kind {
                InlineKind::Link(url) if inline.source == *range => Some(url.as_str()),
                _ => None,
            })
    }
}

#[test]
fn undo_snapshots_share_untouched_rope_chunks() {
    let mut state = Snapshot::new(&"paragraph\n".repeat(100_000));
    let mut history = Vec::new();
    for _ in 0..100 {
        history.push(state.clone());
        state.rope.insert(8, "x");
    }
    let chunks: BTreeMap<_, _> = history
        .iter()
        .chain([&state])
        .flat_map(|snapshot| {
            snapshot
                .rope
                .chunks()
                .map(|chunk| (chunk.as_ptr(), chunk.len()))
        })
        .collect();
    let bytes = chunks.values().sum::<usize>();
    println!("Unique UTF-8 bytes for 100 snapshots plus current document {bytes}");
    assert!(bytes < 2 * state.rope.len_bytes());
    assert_eq!(history[0].rope.len_bytes(), 1_000_000);
}
