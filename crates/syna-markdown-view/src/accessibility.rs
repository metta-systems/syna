use {
    super::MarkdownView,
    syna_a11y::*,
    syna_commands::Command,
    syna_edit::{Caret, Clipboard, Movement},
    syna_layout::{Rect, Size},
    syna_markdown::{InlineKind, Kind},
    syna_widgets::Ui,
};

fn union(left: Rect, right: Rect) -> Rect {
    let x = left.x.min(right.x);
    let y = left.y.min(right.y);
    Rect {
        x,
        y,
        size: Size {
            width: (left.x + left.size.width).max(right.x + right.size.width) - x,
            height: (left.y + left.size.height).max(right.y + right.size.height) - y,
        },
    }
}

const DOCUMENT: NodeId = NodeId(1);
const EDITOR: NodeId = NodeId(6);
const TABLE_PART: u128 = 1 << 122;
const TABLE_TEXT: u128 = 1 << 121;
const TABLE_ROW: u128 = 1 << 120;
const CELL_BITS: u32 = 56;
const CELL_MASK: u128 = (1 << CELL_BITS) - 1;

fn cell_id(key: u64, index: usize) -> NodeId {
    NodeId(TABLE_PART | (u128::from(key) << CELL_BITS) | index as u128)
}

fn cell_text(id: NodeId) -> NodeId {
    NodeId(id.0 | TABLE_TEXT)
}

fn cell_position(id: NodeId) -> Option<(u64, usize)> {
    if id.0 & TABLE_PART == 0 || id.0 & TABLE_ROW != 0 {
        return None;
    }
    Some((
        ((id.0 & !(TABLE_PART | TABLE_TEXT)) >> CELL_BITS) as u64,
        (id.0 & CELL_MASK) as usize,
    ))
}

const STATIC: u128 = 1 << 124;
const LINE: u128 = 1 << 123;
const RUN: u128 = 1 << 125;
const LINK: u128 = 1 << 126;

fn link_id(key: u64, index: usize) -> NodeId {
    NodeId(LINK | (u128::from(key) << CELL_BITS) | index as u128)
}
// Retain the empty caret line after a terminal newline, including an empty buffer.
fn source_lines(source: &str) -> impl Iterator<Item = (usize, &str)> {
    let mut start = 0;
    source
        .match_indices('\n')
        .map(|(index, _)| index + 1)
        .chain(core::iter::once(source.len()))
        .map(move |end| {
            let line = (start, &source[start..end]);
            start = end;
            line
        })
}

impl MarkdownView {
    pub(super) fn clear_reading_focus(&mut self) {
        self.reading_focus = None;
        if self.row_selection != Default::default() {
            self.row_selection = Default::default();
            self.semantic_revision += 1;
        }
    }

    fn focus_block(&mut self, key: u64, reverse: bool) {
        let previous = self.row_selection;
        if let Some((columns, cells)) = self.table_size(key) {
            self.row_selection
                .enter(key, cells.div_ceil(columns), reverse);
        } else {
            self.row_selection = Default::default();
        }
        if self.row_selection != previous {
            self.semantic_revision += 1;
        }
        self.reading_focus = Some(NodeId(STATIC | u128::from(key)));
    }

    pub fn reading_focused(&self) -> bool {
        self.reading_focus.is_some()
    }

    pub fn focus_heading(&mut self, index: usize) {
        let Some(&block) = self.heading_blocks().get(index) else {
            return;
        };
        self.jump(index);
        self.focus_block(self.key(block), false);
    }

    pub fn focus_visible_text(&mut self) {
        let visible = self
            .list()
            .semantics(|_| String::new())
            .items
            .iter()
            .find(|item| !self.document().blocks[item.index].text.trim().is_empty())
            .map(|item| item.key);
        if let Some(key) = visible {
            self.focus_block(key, false);
        } else {
            self.clear_reading_focus();
        }
    }

    fn table_size(&self, key: u64) -> Option<(usize, usize)> {
        let blocks = &self.document().blocks;
        let index = *self.indices.get(&key)?;
        match &blocks[index].kind {
            Kind::Table { alignments, cells } => Some((alignments.len(), cells.len())),
            _ => None,
        }
    }

    fn reveal_cell(&mut self, ui: &Ui, key: u64, index: usize) {
        let Some(top) = self.list().row_top(key) else {
            return;
        };
        let Some((rect, _)) = self
            .list()
            .mounted(key)
            .and_then(|grid| ui.world.children(grid).nth(index))
            .and_then(|cell| ui.layout.geometry(cell))
        else {
            self.scroll(top as f32);
            return;
        };
        let height = self.viewport.height;
        let local_y = rect.y - ui.layout.geometry(self.root()).map_or(0., |pair| pair.0.y);
        if local_y < 0. || rect.size.height > height {
            self.scroll(local_y);
        } else if local_y + rect.size.height > height {
            self.scroll(local_y + rect.size.height - height);
        }
    }

    /// Handle a reading command before the host applies its ordinary scroll binding.
    pub fn navigate_reading(&mut self, ui: &Ui, movement: Movement) -> bool {
        if self.editing()
            || ui.input().focus() != Some(self.root())
            || !ui.accessibility_preferences().screen_reader.is_active()
        {
            return false;
        }
        if !matches!(
            movement,
            Movement::Left | Movement::Right | Movement::Up | Movement::Down
        ) {
            return false;
        }
        if self.step_table(ui, movement) {
            return true;
        }
        if matches!(movement, Movement::Up | Movement::Down) {
            self.step_reading_focus(movement == Movement::Down);
            return true;
        }
        false
    }

    /// At table focus, vertical arrows select rows. Horizontal arrows enter cells.
    /// Once inside, vertical arrows keep the column until the table ends.
    pub fn step_table(&mut self, ui: &Ui, movement: Movement) -> bool {
        let Some(focus) = self.reading_focus else {
            return false;
        };
        let (key, current) = if let Some((key, index)) = cell_position(focus) {
            (key, Some(index))
        } else if focus.0 & STATIC != 0 {
            ((focus.0 ^ STATIC) as u64, None)
        } else {
            return false;
        };
        let Some((columns, count)) = self.table_size(key) else {
            return false;
        };
        let next = match (current, movement) {
            (None, Movement::Up | Movement::Down) => {
                let forward = movement == Movement::Down;
                if let Some(row) = self
                    .row_selection
                    .step(key, count.div_ceil(columns), forward)
                {
                    self.reveal_cell(ui, key, row * columns);
                } else {
                    self.step_reading_focus(forward);
                }
                return true;
            }
            (None, Movement::Right) => Some(0),
            (None, Movement::Left) => count.checked_sub(1),
            (Some(index), Movement::Right) => Some(index + 1),
            (Some(index), Movement::Left) => index.checked_sub(1),
            (Some(index), Movement::Down) => Some(index + columns),
            (Some(index), Movement::Up) => index.checked_sub(columns),
            _ => return false,
        };
        if let Some(index) = next.filter(|&index| index < count) {
            self.reading_focus = Some(cell_text(cell_id(key, index)));
            self.reveal_cell(ui, key, index);
        } else {
            self.step_reading_focus(matches!(movement, Movement::Right | Movement::Down));
        }
        true
    }

    // A pixel step can stay in a tall paragraph or skip several short rows.
    // Use the focused key even at the bottom, where scrolling is clamped.
    pub fn step_reading_focus(&mut self, forward: bool) {
        let blocks = &self.document().blocks;
        let visible = self.list().semantics(|_| String::new());
        let Some(first) = visible.items.first() else {
            return;
        };
        let current = visible.items.iter().find(|item| {
            self.reading_focus == Some(NodeId(STATIC | u128::from(item.key)))
                || self
                    .reading_focus
                    .and_then(cell_position)
                    .is_some_and(|(key, _)| key == item.key)
                || (self.reading_focus.is_none()
                    && self
                        .focused_link()
                        .is_some_and(|link| blocks[item.index].source.contains(&link.start)))
        });
        let readable = |&index: &usize| !blocks[index].text.trim().is_empty();
        let target = if forward {
            let start = current.map_or(first.index, |item| item.index + 1);
            (start..blocks.len()).find(readable)
        } else {
            let end = current.map_or(first.index + 1, |item| item.index);
            (0..end).rev().find(readable)
        };
        if let Some(index) = target {
            let key = self.key(index);
            self.focus_block(key, !forward);
            if !forward && self.row_selection.selected(key).is_some() {
                let bottom = self.list().row_offset(index + 1);
                self.scroll((bottom - self.offset()) as f32 - self.viewport.height);
            } else if let Some(top) = self.list().row_top(key) {
                self.scroll(top as f32);
            }
        }
    }

    pub fn accessibility(&self, ui: &Ui) -> Subtree {
        self.build_accessibility(ui, None)
    }

    /// Supply visible reading geometry or changed source lines to this window.
    pub fn accessibility_update(&self, ui: &Ui, window: &Window) -> Subtree {
        self.build_accessibility(ui, Some(window))
    }

    fn build_accessibility(&self, ui: &Ui, window: Option<&Window>) -> Subtree {
        let editing = self.editing();
        let list = self.list().semantics(|_| String::new());
        let start = list.items.first().map_or(0, |item| item.index);
        let visible = start..start + list.items.len();
        let policy = window.map_or_else(Materialization::default, |window| window.materialization);
        let mut provider = LazyProvider::new(self.document.blocks.len(), visible.clone(), policy);
        if let Some(focus) = self.reading_focus {
            let key = cell_position(focus).map_or((focus.0 ^ STATIC) as u64, |(key, _)| key);
            if let Some(&index) = self.indices.get(&key) {
                provider.pin(index);
            }
        }
        if let Some(link) = self.focused_link() {
            provider.pin(super::projection::active(&self.document, link.start));
        }
        let virtualized = !provider.is_complete();
        let revision = if editing || virtualized || self.focused_link().is_some() {
            None
        } else {
            Some(self.semantic_revision << 1)
        };
        let retained =
            window.filter(|window| revision.is_some() && window.revision(self.root()) == revision);
        let mut nodes = Vec::new();
        if !editing && !virtualized && retained.is_none() {
            nodes.reserve_exact(self.document.blocks.len() * 2 + self.heading_blocks().len() + 1);
        }
        let document_id = self.document_id();
        let mut focus = document_id;
        let mut document = Node::new(if editing {
            Role::MultilineTextInput
        } else {
            Role::Document
        });
        let localized = |message: syna_l10n::Message| {
            ui.translate(self.root(), &message)
                .unwrap_or_else(|_| message.source.into())
        };
        document.set_label(localized(if editing {
            syna_l10n::tr!("Markdown source")
        } else {
            syna_l10n::tr!("Markdown document")
        }));
        let placement = ui.input().placement(self.root());
        document.bounds = ui.accessible_bounds(self.root());
        document.actions.extend([
            Action::Focus,
            Action::SetTextSelection,
            Action::ScrollUp,
            Action::ScrollDown,
        ]);
        let bounds = |index: usize| {
            let item = list
                .items
                .get(index.checked_sub(list.items.first()?.index)?)?;
            let geometry = placement?;
            Some(geometry.project(item.bounds).clipped_to(geometry.clip))
        };
        if editing {
            self.editor_text(&mut document, visible, bounds);
        } else {
            if retained.is_some() {
                provider = LazyProvider::visible(self.document.blocks.len(), visible);
            }
            focus = self.reading_text(&mut document, &mut nodes, bounds, ui, provider, virtualized);
            // The retained selection can span nodes outside the viewport.
            if retained.is_some() {
                document.selection = None;
            }
            if let Some(window) = retained
                && let Some(key) = self.reading_focus
                && window.id(self.root(), key).is_some()
            {
                focus = key;
            }
        }
        nodes.push((document_id, document));
        Subtree {
            revision,
            owner: self.root(),
            root: document_id,
            nodes,
            focus: (ui.input().focus() == Some(self.root())).then_some(focus),
        }
    }

    fn editor_text(
        &self,
        document: &mut Node,
        visible: core::ops::Range<usize>,
        bounds: impl Fn(usize) -> Option<Rect>,
    ) {
        let blocks = &self.document.blocks;
        let mut lines = LazyLines::new(self.document.source().to_owned(), NodeId(LINE));
        for index in visible {
            if let Some(rect) = bounds(index) {
                let first = if index == 0 {
                    0
                } else {
                    lines.line_index(blocks[index].source.start)
                };
                let end = blocks
                    .get(index + 1)
                    .map_or(lines.count(), |next| lines.line_index(next.source.start));
                for line in first..end {
                    lines.set_bounds(line, rect);
                }
            }
        }
        let (anchor, focus) = self.display_selection();
        document.add_action(Action::ReplaceSelectedText);
        document.selection = Some(TextSelection {
            anchor: lines.position(anchor.byte),
            focus: lines.position(focus.byte),
        });
        document.lines = Some(Box::new(lines));
    }

    fn reading_text(
        &self,
        document: &mut Node,
        nodes: &mut Vec<(NodeId, Node)>,
        bounds: impl Fn(usize) -> Option<Rect>,
        ui: &Ui,
        provider: LazyProvider,
        virtualized: bool,
    ) -> NodeId {
        let blocks = &self.document().blocks;
        let (start, end) = self.display_selection();
        let mut focus = DOCUMENT;
        let mut endpoints = [None, None];
        for (index, block) in provider.materialize(|index| (index, &blocks[index])) {
            let key = self.key(index);
            let mut node = Node::new(match block.kind {
                Kind::Heading(_) => Role::Heading,
                Kind::Item { .. } => Role::ListItem,
                Kind::Code | Kind::Mermaid if self.diagrams.get(key).is_none() => Role::Code,
                // Plain paragraphs should be consecutive static text stops,
                // without an extra unnamed group around each one.
                _ => Role::GenericContainer,
            });
            if let Kind::Heading(level) = block.kind {
                node.level = Some(level as usize);
            }
            let run_id = NodeId(RUN | u128::from(key));
            let mut text = String::with_capacity(block.text.len() + 1);
            text.push_str(&block.text);
            if index + 1 < blocks.len() && !text.ends_with('\n') {
                text.push('\n');
            }
            let mut run = Node::new(Role::TextRun);
            run.set_value(text);
            let (anchor, caret) = self.selection_in(index);
            for (endpoint, (position, local)) in
                endpoints.iter_mut().zip([(start, anchor), (end, caret)])
            {
                if (block.source.start..=block.source.end).contains(&position.byte) {
                    *endpoint = Some(TextPosition {
                        node: run_id,
                        character_index: character_count(&block.text[..local.byte]),
                    });
                }
            }
            if let Kind::Table { alignments, cells } = &block.kind {
                let id = NodeId(STATIC | u128::from(key));
                let mut table = Node::new(Role::Table);
                table.read_only = true;
                table.column_count = Some(alignments.len());
                table.row_count = Some(cells.len().div_ceil(alignments.len()));
                table.add_action(Action::Focus);
                table.add_action(Action::ScrollIntoView);
                if self.reading_focus == Some(id) {
                    focus = id;
                }
                if let Some(rect) = bounds(index) {
                    table.set_bounds(rect);
                    run.set_bounds(rect);
                }
                // One run maintains document offsets. The filtered tree exposes
                // the row and cell hierarchy with the mounted grid geometry.
                table.push_child(run_id);
                nodes.push((run_id, run));
                let mut mounted = self
                    .list()
                    .mounted(key)
                    .into_iter()
                    .flat_map(|grid| ui.world.children(grid));
                for (row_index, row_cells) in cells.chunks(alignments.len()).enumerate() {
                    let row_id = NodeId(TABLE_ROW | cell_id(key, row_index).0);
                    let mut row = Node::new(Role::Row);
                    row.row_index = Some(row_index);
                    row.selected = Some(self.row_selection.selected(key) == Some(row_index));
                    let mut row_bounds: Option<Rect> = None;
                    for (column, cell) in row_cells.iter().enumerate() {
                        let cell_id = cell_id(key, row_index * alignments.len() + column);
                        let mut item = Node::new(if row_index == 0 {
                            Role::ColumnHeader
                        } else {
                            Role::Cell
                        });
                        item.row_index = Some(row_index);
                        item.column_index = Some(column);
                        let value = &block.text[cell.display.clone()];
                        item.set_value(value);
                        // AXCell is a container. VoiceOver needs a readable child.
                        // Leave the document's sole TextRun on the table.
                        let text_id = cell_text(cell_id);
                        let mut text = Node::new(Role::Label);
                        text.set_value(value);
                        if value.is_empty() {
                            text.set_label(
                                ui.translate(
                                    self.root(),
                                    &syna_l10n::tr!("Blank"; context = "empty table cell"),
                                )
                                .unwrap_or_else(|_| "Blank".into()),
                            );
                        }
                        for target in [&mut item, &mut text] {
                            target.add_action(Action::Focus);
                            target.add_action(Action::ScrollIntoView);
                        }
                        item.push_child(text_id);
                        if self.reading_focus == Some(text_id) {
                            focus = text_id;
                        }
                        if let Some(rect) = mounted
                            .next()
                            .and_then(|entity| ui.accessible_bounds(entity))
                        {
                            item.set_bounds(rect);
                            text.set_bounds(rect);
                            row_bounds =
                                Some(row_bounds.map_or(rect, |previous| union(previous, rect)));
                        }
                        row.push_child(cell_id);
                        nodes.extend([(cell_id, item), (text_id, text)]);
                    }
                    if let Some(bounds) = row_bounds {
                        row.set_bounds(bounds);
                    }
                    table.push_child(row_id);
                    nodes.push((row_id, row));
                }
                node.push_child(id);
                nodes.push((id, table));
            } else {
                // Preserve separators in document ranges without creating silent stops.
                if block.text.trim().is_empty() {
                    document.push_child(run_id);
                    nodes.push((run_id, run));
                    continue;
                }
                // macOS filters TextRun nodes. Give each block a static text child.
                let label_id = NodeId(STATIC | u128::from(key));
                let mut label = Node::new(Role::Label);
                let description = self.diagrams.get(key).map(|diagram| {
                    let metadata = &diagram.drawing().metadata;
                    let title = if metadata.acc_title.is_empty() {
                        &metadata.title
                    } else {
                        &metadata.acc_title
                    };
                    [title, &metadata.acc_descr]
                        .into_iter()
                        .filter(|part| !part.is_empty())
                        .map(String::as_str)
                        .collect::<Vec<_>>()
                        .join(". ")
                });
                label.set_value(
                    description
                        .as_deref()
                        .filter(|text| !text.is_empty())
                        .unwrap_or(&block.text),
                );
                label.add_action(Action::Focus);
                label.add_action(Action::ScrollIntoView);
                if self.reading_focus == Some(label_id) {
                    focus = label_id;
                }
                if virtualized {
                    label.position = Some(index);
                    label.total = Some(blocks.len());
                }
                label.children = vec![run_id];
                if let Some(rect) = bounds(index) {
                    node.set_bounds(rect);
                    label.set_bounds(rect);
                    run.set_bounds(rect);
                }
                nodes.extend([(run_id, run), (label_id, label)]);
                // A plain paragraph already has a focusable static text node.
                // Keep grouping for links, tables and semantic block roles.
                if node.role == Role::GenericContainer
                    && !block
                        .inline
                        .iter()
                        .any(|span| matches!(span.kind, InlineKind::Link(_)))
                {
                    document.push_child(label_id);
                    continue;
                }
                node.push_child(label_id);
            }
            for (inline_index, inline) in block.inline.iter().enumerate() {
                if let InlineKind::Link(destination) = &inline.kind {
                    let id = link_id(key, inline_index);
                    let mut link = Node::new(Role::Link);
                    link.set_label(&block.text[inline.display.clone()]);
                    link.url = Some(destination.clone());
                    if let Some(rect) = bounds(index) {
                        link.set_bounds(rect);
                    }
                    link.add_action(Action::Focus);
                    link.add_action(Action::Click);
                    node.push_child(id);
                    nodes.push((id, link));
                    if self.reading_focus.is_none() && self.focused_link() == Some(&inline.source) {
                        focus = id;
                    }
                }
            }
            document.push_child(NodeId(key.into()));
            nodes.push((NodeId(key.into()), node));
        }
        if let [Some(anchor), Some(focus)] = endpoints {
            document.selection = Some(TextSelection { anchor, focus });
        }
        focus
    }

    fn document_id(&self) -> NodeId {
        if self.editing() { EDITOR } else { DOCUMENT }
    }

    fn accessible_caret(&self, position: TextPosition) -> Option<Caret> {
        let byte = |text: &str| byte_offset(text, position.character_index);
        let document = self.document();
        if self.editing() {
            let index = usize::try_from(position.node.0 ^ LINE).ok()?;
            let (offset, line) = source_lines(document.source()).nth(index)?;
            return Some(Caret::at(offset + byte(line)?));
        }
        let key = u64::try_from(position.node.0 ^ RUN).ok()?;
        let index = *self.indices.get(&key)?;
        let text = &document.blocks[index].text;
        if let Some(offset) = byte(text) {
            self.position(index, offset)
        } else if !text.ends_with('\n') && position.character_index == character_count(text) + 1 {
            self.position(index + 1, 0)
        } else {
            None
        }
    }

    /// Handle a request routed to this mount. Return an activated URL for host policy.
    pub fn accessible_request(
        &mut self,
        ui: &mut Ui,
        request: Request,
        clipboard: &mut dyn Clipboard,
    ) -> Option<String> {
        match self.route_access(ui, request, clipboard) {
            syna_components::AccessResult::Open(url) => Some(url),
            _ => None,
        }
    }

    pub(super) fn route_access(
        &mut self,
        ui: &mut Ui,
        request: Request,
        clipboard: &mut dyn Clipboard,
    ) -> syna_components::AccessResult {
        use syna_components::AccessResult;
        if request.owner != self.root() || !ui.world.contains(self.root()) {
            return AccessResult::Unhandled;
        }
        let id = request.target;
        let action = request.action;
        if id == self.document_id()
            && (action == Action::SetTextSelection
                || (action == Action::ReplaceSelectedText && self.editing()))
        {
            if let Some(edit) = request.into_edit(|position| self.accessible_caret(position)) {
                self.focus(ui);
                self.command(ui, Command::Custom(edit), clipboard);
                return AccessResult::Handled;
            }
            return AccessResult::Unhandled;
        }

        if !self.editing()
            && matches!(action, Action::Focus | Action::ScrollIntoView)
            && let Some((key, index)) = cell_position(id)
            && self.table_size(key).is_some_and(|(_, count)| index < count)
        {
            if action == Action::Focus {
                self.focus(ui);
                self.focus_block(key, false);
                self.reading_focus = Some(cell_text(id));
            }
            self.reveal_cell(ui, key, index);
            return AccessResult::Handled;
        }
        match (id, action) {
            (_, Action::Focus) if id == self.document_id() => {
                self.link = None;
                self.clear_reading_focus();
                self.focus(ui);
            }
            (_, Action::Focus | Action::ScrollIntoView)
                if !self.editing() && id.0 & STATIC != 0 =>
            {
                let key = (id.0 ^ STATIC) as u64;
                if let Some(top) = self.list().row_top(key) {
                    if action == Action::Focus {
                        self.focus(ui);
                        self.focus_block(key, false);
                    }
                    if top < 0. || top >= f64::from(self.viewport.height) {
                        self.scroll(top as f32);
                    }
                } else {
                    return AccessResult::Unhandled;
                }
            }
            (_, Action::ScrollDown | Action::ScrollUp) if id == self.document_id() => {
                self.page(if action == Action::ScrollDown {
                    1.
                } else {
                    -1.
                });
                if !self.editing() {
                    self.focus_visible_text();
                }
            }
            (_, Action::Focus | Action::Click) if id.0 & LINK != 0 && !self.editing() => {
                for block in 0..self.document().blocks.len() {
                    let index = (id.0 & CELL_MASK) as usize;
                    if id == link_id(self.key(block), index) && self.select_link(block, index) {
                        self.focus(ui);
                        if action == Action::Focus {
                            let start = self.document().blocks[block].inline[index].display.start;
                            self.reveal_position(ui, block, Caret::at(start));
                            return AccessResult::Handled;
                        }
                        return self.destination().map_or(AccessResult::Unhandled, |url| {
                            AccessResult::Open(url.to_owned())
                        });
                    }
                }
                return AccessResult::Unhandled;
            }
            _ => return AccessResult::Unhandled,
        }
        AccessResult::Handled
    }
}
