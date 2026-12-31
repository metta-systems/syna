use {
    super::*,
    projection::Overlay,
    ropey::Rope,
    syna_edit::{Clipboard, Edit, Movement, Operation, UnicodeSegmentation},
};

#[derive(Clone)]
pub(super) struct Snapshot {
    rope: Rope,
    words: usize,
    selection: Selection,
}

impl Snapshot {
    pub(super) fn new(source: &str) -> Self {
        Self {
            rope: Rope::from_str(source),
            words: source.unicode_words().count(),
            selection: Selection::default(),
        }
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
        (self.state.selection.anchor, self.state.selection.focus)
    }

    pub fn display_selection(&self) -> (Caret, Caret) {
        if let Some(composition) = &self.composition {
            let caret = composition
                .cursor
                .map_or_else(|| Caret::at(composition.range.end), |cursor| cursor.focus);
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
        let composing = self.composition.take().is_some();
        self.clear_reading_focus();
        self.semantic_revision += 1;
        self.link = None;
        self.focus(ui);
        if composing || self.has_mermaid || !self.reproject(ui) {
            self.refresh(ui, false);
        }
    }

    /// Move the source overlay without reparsing unchanged Markdown.
    fn reproject(&mut self, ui: &mut Ui) -> bool {
        if matches!(self.overlay, Overlay::Structural) {
            return false;
        }
        let byte = self.state.selection.focus.byte;
        let next = if self.editing {
            let Some(index) = projection::editable_block(&self.document, byte) else {
                return false;
            };
            if matches!(self.document.blocks[index].kind, Kind::Table { .. }) {
                return false;
            }
            Some(index)
        } else {
            None
        };
        let previous = match core::mem::replace(&mut self.overlay, Overlay::Clean) {
            Overlay::Replaced(index, original) => {
                self.document.blocks[index] = *original;
                Some(index)
            }
            _ => None,
        };
        if let Some(index) = next {
            self.overlay = projection::reveal(&mut self.document, byte);
            if previous != next && matches!(self.overlay, Overlay::Replaced(..)) {
                self.update_block(ui, index);
            }
        }
        if let Some(index) = previous {
            self.update_block(ui, index);
        }
        #[cfg(feature = "declarative")]
        self.publish(ui);
        true
    }

    fn update_block(&mut self, ui: &mut Ui, index: usize) {
        self.drag_anchor = None;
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
        if self.viewport.width > 0. {
            let height = self.style.height(ui, block, self.viewport);
            if self.heights[index] != height {
                self.headings.take();
            }
            self.heights[index] = height;
            self.list.set_height(key, height);
        }
    }

    pub(super) fn refresh(&mut self, ui: &mut Ui, reveal: bool) {
        #[cfg(feature = "declarative")]
        self.publish(ui);
        let mut source = self.state.rope.to_string();
        if let Some(composition) = &self.composition {
            source.replace_range(self.state.selection.range(), &composition.text);
        } else if self.state.selection.range().is_empty() && !self.state.selection.valid(&source) {
            self.state.selection =
                Selection::after_splice(&source, self.state.selection.focus.byte);
        }
        let mut parsed = Document::parse(source);
        self.has_mermaid = parsed
            .blocks
            .iter()
            .any(|block| block.kind == Kind::Mermaid);
        self.overlay = if self.editing {
            for block in &mut parsed.blocks {
                if block.kind == Kind::Mermaid {
                    block.kind = Kind::Code;
                }
            }
            projection::reveal(&mut parsed, self.display_selection().1.byte)
        } else {
            Overlay::Clean
        };
        self.reconcile(ui, parsed);
        if reveal {
            self.reveal_caret(ui);
        }
    }

    /// Reveal the saved insertion point when keyboard focus returns to the editor.
    pub fn reveal_caret(&mut self, ui: &mut Ui) {
        let index = projection::active(&self.document, self.display_selection().1.byte);
        if index >= self.document.blocks.len() || self.viewport.width == 0. {
            return;
        }
        self.reveal_position(ui, index, self.selection_in(index).1);
    }

    pub(super) fn reveal_position(&mut self, ui: &mut Ui, index: usize, position: Caret) {
        let block = &self.document.blocks[index];
        let shaped = self.style.shape(ui, block, self.viewport);
        let caret = shaped.caret(position);
        let padding = self.style.block(&block.kind, self.viewport.width).0.padding;
        let height = shaped.height().ceil() + padding.top + padding.bottom;
        if self.heights[index] != height {
            self.headings.take();
        }
        self.heights[index] = height;
        self.list.set_height(self.keys[index], height);
        self.list
            .reveal_region(self.keys[index], padding.top + caret.y, caret.size.height);
    }

    fn splice(&mut self, ui: &mut Ui, range: Range<usize>, text: &str) {
        if self.document.source()[range.clone()] == *text {
            if !range.is_empty() {
                self.state.selection = Selection::collapsed(Caret::at(range.end));
                self.refresh(ui, true);
            }
            return;
        }
        self.history.record(self.state.clone());
        let collapsed = self.state.selection.range().is_empty();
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
        self.state.selection = Selection::collapsed(Caret::at(range.start + text.len()));
        let index = projection::active(&self.document, range.start);
        let local = match self.overlay {
            Overlay::Clean => true,
            Overlay::Replaced(previous, _) => index == previous,
            Overlay::Structural => false,
        };
        let prose = collapsed
            && matches!(self.overlay, Overlay::Clean)
            && self.document.edit_prose(index, range.clone(), text);
        if prose || (local && self.document.edit_paragraph(index, range, text)) {
            self.state.selection =
                Selection::after_splice(self.document.source(), self.state.selection.focus.byte);
            if !prose {
                let byte = self.state.selection.focus.byte;
                if projection::editable_block(&self.document, byte) != Some(index) {
                    self.refresh(ui, true);
                    return;
                }
                self.overlay = projection::reveal(&mut self.document, byte);
            }
            #[cfg(feature = "declarative")]
            self.publish(ui);
            self.update_block(ui, index);
            self.reveal_caret(ui);
        } else {
            self.refresh(ui, true);
        }
    }

    pub fn preedit(&mut self, ui: &mut Ui, text: String, cursor: Option<(usize, usize)>) {
        if !self.editing || ui.input().focus() != Some(self.root()) {
            return;
        }
        // Wayland can clear preedit after a cursor-area update. Revealing the
        // caret for a redundant clear would undo a scroll away from it.
        if text.is_empty() && self.composition.is_none() {
            return;
        }
        self.composition = Composition::new(self.state.selection, &text, cursor, None);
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
            self.splice(ui, self.state.selection.range(), text);
        }
    }

    fn moved(&self, ui: &mut Ui, direction: Movement, extend: bool) -> Caret {
        let byte = self.state.selection.focus.byte;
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
                previous_boundary(self.document.source(), byte)
            } else {
                next_boundary(self.document.source(), byte)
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
        self.state.selection.focus
    }

    fn copied(&self) -> String {
        let range = self.state.selection.range();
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
        self.command_outcome(ui, command, clipboard) == syna_edit::Outcome::Changed
    }

    pub(super) fn command_outcome(
        &mut self,
        ui: &mut Ui,
        command: Operation,
        clipboard: &mut dyn Clipboard,
    ) -> syna_edit::Outcome {
        use syna_edit::Outcome;
        if ui.input().focus() != Some(self.root())
            || !ui.world.contains(self.root())
            || self.composing()
        {
            return Outcome::Unchanged;
        }
        self.clear_reading_focus();
        self.semantic_revision += 1;
        self.link = None;
        let command = match command {
            Command::Custom(Edit::Move { direction, extend }) => {
                let caret = self.moved(ui, direction, extend);
                self.state
                    .selection
                    .point(self.document.source(), caret, extend);
                None
            }
            Command::Copy if !self.editing => {
                return if self.state.selection.range().is_empty() {
                    Outcome::Unchanged
                } else if clipboard.write(&self.copied()) {
                    Outcome::Changed
                } else {
                    Outcome::ClipboardUnavailable
                };
            }
            Command::SelectAll | Command::Custom(Edit::Select { .. }) => Some(command),
            _ if !self.editing => return Outcome::Unchanged,
            Command::Custom(Edit::Newline) if self.document.source().contains("\r\n") => {
                Some(Command::Custom(Edit::Insert("\r\n".into())))
            }
            command => Some(command),
        };
        let mut restored = false;
        if let Some(command) = command {
            let change =
                match self
                    .state
                    .selection
                    .resolve(self.document.source(), command, clipboard)
                {
                    Ok(change) => change,
                    Err(outcome) => return outcome,
                };
            match change {
                Change::Copied => return Outcome::Changed,
                Change::Select(selection) => self.state.selection = selection,
                Change::Undo => {
                    restored = true;
                    if !self.history.undo(&mut self.state) {
                        return Outcome::Unchanged;
                    }
                }
                Change::Redo => {
                    restored = true;
                    if !self.history.redo(&mut self.state) {
                        return Outcome::Unchanged;
                    }
                }
                Change::Replace { range, text } => {
                    self.splice(ui, range, &text);
                    return Outcome::Changed;
                }
            }
        }
        if self.editing && (restored || !self.reproject(ui)) {
            self.refresh(ui, true);
        } else {
            self.reveal_caret(ui);
        }
        Outcome::Changed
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
        self.clear_reading_focus();
        let index = self.indices[&key];
        let block = &self.document.blocks[index];
        let padding = self.style.block(&block.kind, self.viewport.width).0.padding;
        let shaped = self.style.shape(ui, block, self.viewport);
        let x = point[0] - padding.left;
        let y = point[1] - self.list.row_top(key).unwrap() as f32 - padding.top;
        let hit = shaped.hit(x, y);
        self.state.selection.point(
            self.document.source(),
            Caret {
                byte: projection::source(block, hit.byte, hit.upstream),
                ..hit
            },
            extend,
        );
        self.semantic_revision += 1;
        self.link = None;
        if self.editing {
            if !self.reproject(ui) {
                self.refresh(ui, false);
            }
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
        self.clear_reading_focus();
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
        self.reveal_position(ui, index, Caret::at(inline.display.start));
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
        self.link = Some(link.source.clone());
        self.clear_reading_focus();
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
