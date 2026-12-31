//! A document view mounted into a caller-owned UI. Supply fonts before resizing.
extern crate alloc;

mod accessibility;
#[cfg(feature = "declarative")]
mod declarative;
mod diagrams;
mod editing;
mod projection;
mod services;
mod table;

#[cfg(feature = "declarative")]
use syna_core::Signal;

use {
    alloc::collections::BTreeMap,
    core::ops::Range,
    editing::Snapshot,
    syna_commands::Command,
    syna_components::Registration,
    syna_core::{
        Attached, Background, Decorations, Entity, Label, LayoutStyle, PaintStyle, TextStyle,
    },
    syna_edit::{
        Caret, Change, Composition, History, Selection, Shaped, next_boundary, previous_boundary,
    },
    syna_layout::{Align, Constraints, Insets, Rect, Size},
    syna_layout_flex::{Flex, FlexItem},
    syna_layout_grid::{Grid, GridPlacement, Track},
    syna_markdown::{Block, Document, InlineKind, Kind},
    syna_text::{FaceStyle, StyledRange},
    syna_theme::{Colors, Theme},
    syna_widgets::{
        Container, Localization, Ui,
        list::{KeyedList, ListAction, ListAnchor},
    },
    table::{Shape, TableLayout},
};

fn fill(ui: &mut Ui, entity: Entity, color: u32) {
    ui.world
        .set_style(
            entity,
            PaintStyle::BACKGROUND,
            Background {
                bounds: None,
                color,
            },
        )
        .unwrap();
}

#[derive(Clone, Copy)]
struct DocumentStyle {
    colors: Colors,
    scale: f32,
}

impl DocumentStyle {
    fn resolve(ui: &Ui, root: Entity) -> Self {
        Self {
            colors: Colors::resolve(&ui.world, root),
            scale: ui.world.resolve(root, Theme::SCALE).unwrap().value,
        }
    }

    fn block(self, kind: &Kind, width: f32) -> (Flex, f32, u32, u32) {
        let colors = self.colors;
        let (size, top, bottom, color, background) = match kind {
            Kind::Heading(1) => (34., 34., 14., colors.text, colors.surface),
            Kind::Heading(_) => (24., 22., 10., colors.accent, colors.surface),
            Kind::Quote => (17., 15., 15., colors.accent, colors.tint),
            Kind::Code | Kind::Mermaid => (15., 12., 12., colors.code_text, colors.code_surface),
            Kind::Table { .. } => (15., 4., 15., colors.text, colors.surface),
            Kind::Item { .. } => (16., 4., 5., colors.text, colors.surface),
            Kind::Footnote | Kind::Rule => (14., 14., 14., colors.emphasis, colors.surface),
            _ => (17., 4., 15., colors.text, colors.surface),
        };
        let margin = ((width - 680.) / 2.).max((width * 0.07).min(42.));
        let indent = match kind {
            Kind::Item { depth } => 16. * (*depth).min(5) as f32,
            Kind::Quote => 18.,
            _ => 0.,
        };
        (
            Flex {
                padding: Insets {
                    left: margin + indent,
                    right: margin,
                    top,
                    bottom,
                },
                ..Default::default()
            },
            size * self.scale,
            color,
            background,
        )
    }

    fn shape(self, ui: &mut Ui, block: &Block, viewport: Size) -> Shape {
        let (layout, size, ..) = self.block(&block.kind, viewport.width);
        if matches!(block.kind, Kind::Table { .. }) {
            return Shape::Table(TableLayout::new(
                ui,
                block,
                layout.padding.inner(viewport).width.max(1.),
                size,
            ));
        }
        Shape::Text(
            ui.layout
                .shape_styled(
                    &block.text,
                    size,
                    layout.padding.inner(viewport).width.max(1.),
                    &styles(block),
                )
                .expect("install fonts before laying out Markdown"),
        )
    }

    fn height(self, ui: &mut Ui, block: &Block, viewport: Size) -> f32 {
        let padding = self.block(&block.kind, viewport.width).0.padding;
        self.shape(ui, block, viewport).height().ceil() + padding.top + padding.bottom
    }
}

fn styles(block: &Block) -> Vec<StyledRange> {
    if matches!(block.kind, Kind::Code | Kind::Mermaid) {
        return vec![StyledRange {
            range: 0..block.text.len(),
            style: FaceStyle::Monospace,
        }];
    }
    block
        .inline
        .iter()
        .filter_map(|inline| {
            Some(StyledRange {
                range: inline.display.clone(),
                style: match inline.kind {
                    InlineKind::Strong => FaceStyle::Strong,
                    InlineKind::Emphasis => FaceStyle::Emphasis,
                    InlineKind::Code => FaceStyle::Monospace,
                    _ => return None,
                },
            })
        })
        .collect()
}

/// Owns one virtualized subtree and its source, history and selection.
/// Call [Self::resize] with the assigned content size, then [Self::update]
/// before committing the host UI frame. Remove the subtree with [Self::unmount].
pub struct MarkdownView {
    font_revision: u64,
    semantic_revision: u64,
    catalog: Option<alloc::sync::Arc<syna_l10n::Catalog>>,
    reading_focus: Option<syna_a11y::NodeId>,
    row_selection: syna_widgets::table::RowSelection,
    list: KeyedList,
    diagrams: diagrams::Diagrams,
    style: DocumentStyle,
    viewport: Size,
    pending_scroll: f64,
    heights: Vec<f32>,
    document: Document,
    overlay: projection::Overlay,
    indices: BTreeMap<u64, usize>,
    keys: Vec<u64>,
    next: u64,
    // Reuse the same display byte throughout a drag to avoid rounding to
    // a different line start at every intermediate width.
    drag_anchor: Option<(u64, Caret, f32, f32)>,
    heading_indices: Vec<usize>,
    headings: core::cell::OnceCell<Vec<(usize, f64)>>,
    now: core::time::Duration,
    #[cfg(feature = "declarative")]
    outputs: Option<(Signal<f32>, Signal<bool>)>,
    state: Snapshot,
    history: History<Snapshot>,
    has_mermaid: bool,
    editing: bool,
    composition: Option<Composition>,
    link: Option<Range<usize>>,
    caret: Option<Rect>,
    caret_origin: [f32; 2],
}

impl MarkdownView {
    pub fn mount(ui: &mut Ui, parent: Container, source: String) -> Self {
        let list = KeyedList::new(ui);
        ui.world.attach(parent.0, list.root.0).unwrap();
        ui.world
            .insert(list.root.0, syna_input::Interactive::default())
            .unwrap();
        let mut view = Self {
            semantic_revision: 0,
            font_revision: ui.layout.font_revision(),
            catalog: None,
            reading_focus: None,
            row_selection: Default::default(),
            style: DocumentStyle::resolve(ui, list.root.0),
            list,
            diagrams: Default::default(),
            heights: vec![],
            viewport: Size::default(),
            pending_scroll: 0.,
            document: Document::parse(""),
            overlay: projection::Overlay::Clean,
            indices: BTreeMap::new(),
            keys: vec![],
            next: 10,
            drag_anchor: None,
            heading_indices: vec![],
            headings: Default::default(),
            now: core::time::Duration::ZERO,
            #[cfg(feature = "declarative")]
            outputs: None,
            state: Snapshot::new(&source),
            history: History::default(),
            has_mermaid: false,
            editing: false,
            composition: None,
            link: None,
            caret: None,
            caret_origin: [0.; 2],
        };
        Registration::new(ui, &view)
            .accessible()
            .focusable()
            .editable()
            .ime_target()
            .command_target::<syna_edit::Edit>()
            .after_layout();
        let parsed = Document::parse(source);
        view.has_mermaid = parsed
            .blocks
            .iter()
            .any(|block| block.kind == Kind::Mermaid);
        view.reconcile(ui, parsed);
        view
    }

    pub fn root(&self) -> Entity {
        self.list.root.0
    }

    pub fn list(&self) -> &KeyedList {
        &self.list
    }

    /// Current presentation, including transient IME text and revealed syntax.
    /// Use [Self::source] for committed Markdown.
    pub fn document(&self) -> &Document {
        &self.document
    }

    pub fn heading_blocks(&self) -> &[usize] {
        &self.heading_indices
    }

    /// Index in the outline, or zero before the first heading.
    pub fn active_heading(&self) -> usize {
        self.heading_indices
            .partition_point(|&index| self.list.row_offset(index) <= self.offset() + 0.5)
            .saturating_sub(1)
    }

    /// Snapshot of outline positions, including estimated offscreen offsets.
    pub fn headings(&self) -> &[(usize, f64)] {
        self.headings.get_or_init(|| {
            self.heading_indices
                .iter()
                .map(|&index| (index, self.list.row_offset(index)))
                .collect()
        })
    }

    pub fn key(&self, index: usize) -> u64 {
        self.keys[index]
    }

    pub fn unmount(self, ui: &mut Ui) {
        #[cfg(feature = "declarative")]
        if let Some((words, editing)) = self.outputs {
            ui.world.remove_signal(words);
            ui.world.remove_signal(editing);
        }
        ui.world.despawn(self.root());
    }

    pub fn replace(&mut self, ui: &mut Ui, source: String) {
        self.state = Snapshot::new(&source);
        self.clear_reading_focus();
        self.history = History::default();
        self.link = None;
        self.composition = None;
        self.refresh(ui, false);
    }

    fn reconcile(&mut self, ui: &mut Ui, document: Document) {
        let old = &self.document.blocks;
        let new = &document.blocks;
        let same = |(left, right): (&syna_markdown::Block, &syna_markdown::Block)| {
            left.text == right.text
                && match (&left.kind, &right.kind) {
                    // Absolute source offsets shift when text before a table changes.
                    (
                        Kind::Table {
                            alignments: left_columns,
                            cells: left_cells,
                        },
                        Kind::Table {
                            alignments: right_columns,
                            cells: right_cells,
                        },
                    ) => {
                        left_columns == right_columns
                            && left_cells
                                .iter()
                                .map(|cell| &cell.display)
                                .eq(right_cells.iter().map(|cell| &cell.display))
                    }
                    _ => left.kind == right.kind,
                }
                && left
                    .inline
                    .iter()
                    .map(|span| (&span.kind, &span.display))
                    .eq(right.inline.iter().map(|span| (&span.kind, &span.display)))
        };
        let prefix = old.iter().zip(new).take_while(|pair| same(*pair)).count();
        let suffix = old[prefix..]
            .iter()
            .rev()
            .zip(new[prefix..].iter().rev())
            .take_while(|pair| same(*pair))
            .count();
        let count = new.len() - prefix - suffix;
        if prefix == old.len() && prefix == new.len() {
            self.semantic_revision += 1;
            self.drag_anchor = None;
            self.document = document;
            return;
        }
        self.heights
            .splice(prefix..old.len() - suffix, core::iter::repeat_n(0., count));
        self.keys.splice(
            prefix..old.len() - suffix,
            self.next..self.next + count as u64,
        );
        self.next += count as u64;
        self.indices = self
            .keys
            .iter()
            .enumerate()
            .map(|(index, &key)| (key, index))
            .collect();
        self.diagrams.retain(&self.indices);
        self.semantic_revision += 1;
        self.drag_anchor = None;
        self.document = document;
        self.heading_indices = self.document.headings().map(|(index, _)| index).collect();
        self.headings.take();
        // Keep surviving rows as estimates. Newly inserted rows start with
        // approximately one line and are measured before becoming visible.
        let pending = self.list.pending_measurements();
        for (index, height) in self.heights.iter_mut().enumerate() {
            if *height == 0. {
                *height = if self.viewport.width > 0. && self.keys.len() <= 32 {
                    self.diagrams.height(
                        self.keys[index],
                        self.style,
                        ui,
                        &self.document.blocks[index],
                        self.viewport,
                    )
                } else {
                    40.
                };
            }
        }
        self.list
            .replace(self.keys.iter().copied().zip(self.heights.iter().copied()));
        if pending || self.keys.len() > 32 || self.viewport.width == 0. {
            self.list.invalidate_heights();
        }
        self.measure_rows(ui, None);
    }

    fn measure_rows(&mut self, ui: &mut Ui, now: Option<core::time::Duration>) {
        let size = self.viewport;
        let overscan = if self.keys.len() <= 32 { 32 } else { 2 };
        let mut measure = |ui: &mut Ui, key| {
            let index = self.indices[&key];
            let height =
                self.diagrams
                    .height(key, self.style, ui, &self.document.blocks[index], size);
            if self.heights[index] != height {
                self.headings.take();
            }
            self.heights[index] = height;
            height
        };
        if let Some(now) = now {
            self.list.prepare_window(ui, now, measure);
        } else {
            self.list.measure_window(overscan, |key| measure(ui, key));
        }
    }

    // Preserve the text at the leading edge of a tall paragraph. The displayed
    // byte identifies the same source position while only width is changing.
    fn resize_anchor(&mut self, ui: &mut Ui, size: Size) -> ListAnchor {
        let Some(key) = self.list.key_at([0., 0.]) else {
            return ListAnchor::Leading;
        };
        let index = self.indices[&key];
        let block = &self.document.blocks[index];
        let top = self.list.row_top(key).unwrap() as f32;
        let padding = self
            .style
            .block(&block.kind, self.viewport.width)
            .0
            .padding
            .top;
        if top >= -padding || !matches!(block.kind, Kind::Paragraph | Kind::Code | Kind::Quote) {
            return ListAnchor::Leading;
        }
        let (hit, viewport_y) = match self.drag_anchor {
            Some((saved, hit, viewport_y, expected))
                if saved == key && (expected - top).abs() < 0.01 =>
            {
                (hit, viewport_y)
            }
            _ => {
                let old = self.style.shape(ui, block, self.viewport);
                let hit = old.hit(0., -top - padding);
                (hit, top + padding + old.caret(hit).y)
            }
        };
        let padding = self.style.block(&block.kind, size.width).0.padding;
        let next = self.style.shape(ui, block, size);
        let height = next.height().ceil() + padding.top + padding.bottom;
        self.heights[index] = height;
        self.list.set_height(key, height);
        let local_y = padding.top + next.caret(hit).y;
        self.drag_anchor = Some((key, hit, viewport_y, viewport_y - local_y));
        ListAnchor::Point {
            key,
            local_y,
            viewport_y,
        }
    }

    pub fn resize(&mut self, ui: &mut Ui, size: Size) {
        if self.viewport == size {
            return;
        }
        let first = self.viewport.width == 0.;
        let width_changed = self.viewport.width != size.width;
        let anchor = if width_changed && !first && size.width > 0. && self.caret.is_none() {
            self.resize_anchor(ui, size)
        } else {
            ListAnchor::Leading
        };
        self.viewport = size;
        self.list.resize_window(size, anchor);
        if let ListAnchor::Point { key, .. } = anchor {
            self.list.set_height(key, self.heights[self.indices[&key]]);
        } else {
            self.drag_anchor = None;
        }
        if width_changed {
            self.headings.take();
        }
        if first && self.pending_scroll != 0. && size.width > 0. {
            self.measure_rows(ui, None);
            self.list.apply(ListAction::Scroll(core::mem::take(
                &mut self.pending_scroll,
            )));
        }
        self.measure_rows(ui, None);
        if self.caret.is_some() {
            self.reveal_caret(ui);
            self.measure_rows(ui, None);
        }
        if !width_changed {
            return;
        }
        let viewport = size;
        for (key, row) in self.list.rows() {
            if matches!(
                self.document.blocks[self.indices[&key]].kind,
                Kind::Table { .. }
            ) {
                continue;
            }
            let layout = self
                .style
                .block(
                    &self.document.blocks[self.indices[&key]].kind,
                    viewport.width,
                )
                .0;
            ui.world
                .set(row, LayoutStyle::CONTAINER, layout.into())
                .unwrap();
        }
    }

    pub fn scroll(&mut self, delta: f32) {
        // Layout-driven hosts can receive input before the first allocated slot.
        if self.viewport.width == 0. {
            self.pending_scroll = (self.pending_scroll + f64::from(delta)).max(0.);
            return;
        }
        self.list.apply(ListAction::Scroll(delta.into()));
    }

    pub fn page(&mut self, direction: f32) {
        self.scroll(direction * self.viewport.height * 0.87);
    }

    pub fn offset(&self) -> f64 {
        self.list.offset()
    }

    pub fn jump(&mut self, index: usize) {
        if let Some(&block) = self.heading_indices.get(index) {
            let top = self.list.row_offset(block);
            self.list.apply(ListAction::Scroll(top - self.offset()));
        }
    }

    pub fn section(&mut self, forward: bool) {
        let offset = self.offset();
        let index = if forward {
            self.heading_indices
                .partition_point(|&block| self.list.row_offset(block) <= offset + 0.5)
        } else {
            self.heading_indices
                .partition_point(|&block| self.list.row_offset(block) < offset - 0.5)
                .saturating_sub(1)
        };
        self.jump(index)
    }

    pub fn caret(&self) -> Option<Rect> {
        self.caret
    }

    pub fn selection_in(&self, index: usize) -> (Caret, Caret) {
        let block = &self.document.blocks[index];
        let local = |position: Caret| Caret {
            byte: projection::display(block, position.byte),
            ..position
        };
        let (anchor, focus) = self.display_selection();
        (local(anchor), local(focus))
    }

    /// Use the host clock to pace deferred offscreen measurements.
    pub fn update_at(
        &mut self,
        ui: &mut Ui,
        now: core::time::Duration,
    ) -> Result<(), syna_world::BindingError> {
        self.now = now;
        self.update(ui)
    }

    /// Commit token bindings before resolving document metrics and paint.
    pub fn update(&mut self, ui: &mut Ui) -> Result<(), syna_world::BindingError> {
        // Focus can leave through an accessibility action without a window blur.
        if self.composing() && ui.input().focus() != Some(self.root()) {
            syna_components::ImeTarget::cancel_ime(self, ui);
        }
        ui.world.commit()?;
        // A new catalog can change even offscreen empty-cell descriptions.
        let catalog = ui
            .world
            .resolve(self.root(), Localization::CATALOG)
            .and_then(|property| property.value);
        if self.catalog.as_ref().map(alloc::sync::Arc::as_ptr)
            != catalog.as_ref().map(alloc::sync::Arc::as_ptr)
        {
            self.semantic_revision += 1;
            self.catalog = catalog;
        }
        let previous = self.style;
        self.style = DocumentStyle::resolve(ui, self.root());
        let style = self.style;
        let colors = style.colors;
        let fonts_changed = self.font_revision != ui.layout.font_revision();
        self.font_revision = ui.layout.font_revision();
        if (previous.scale != style.scale || fonts_changed) && self.viewport.width > 0. {
            self.list.invalidate_heights();
            self.measure_rows(ui, None);
            if self.caret.is_some() {
                self.reveal_caret(ui);
            }
        }
        self.measure_rows(ui, Some(self.now));
        fill(ui, self.root(), colors.surface);
        let viewport = self.viewport;
        self.list.reconcile(ui, |ui, key| {
            let block = &self.document.blocks[self.indices[&key]];
            let (layout, ..) = style.block(&block.kind, viewport.width);
            let row = ui.container(layout);
            if matches!(block.kind, Kind::Table { .. }) {
                return row;
            }
            if self.diagrams.get(key).is_some() {
                let canvas = row.child(ui, Flex::default());
                ui.world
                    .set(
                        canvas.0,
                        Attached::<FlexItem>::VALUE,
                        FlexItem::weighted(1.),
                    )
                    .unwrap();
                return row;
            }
            let entity = row.label(ui, &block.text).0;
            let spans = styles(block);
            if !spans.is_empty() {
                ui.world.set(entity, TextStyle::SPANS, spans).unwrap();
            }
            row
        });
        self.caret = None;
        let active = projection::active(&self.document, self.display_selection().1.byte);

        let origin = ui
            .layout
            .geometry(self.root())
            .map(|pair| pair.0)
            .unwrap_or_default();
        for (key, row) in self.list.rows() {
            let index = self.indices[&key];
            let block = &self.document.blocks[index];
            if self.diagrams.update(key, style, ui, row, viewport) {
                continue;
            }
            let is_table = matches!(block.kind, Kind::Table { .. });
            let (anchor, focus) = self.selection_in(index);
            let mut marks = Decorations::default();
            let show_caret =
                self.editing && index == active && ui.input().focus() == Some(self.root());
            let shape =
                (is_table || show_caret || !block.inline.is_empty() || anchor.byte != focus.byte)
                    .then(|| style.shape(ui, block, viewport));
            if let Some(shaped) = &shape {
                for inline in &block.inline {
                    for mut rect in shaped.selection(
                        Caret::at(inline.display.start),
                        Caret::at(inline.display.end),
                    ) {
                        let color = match inline.kind {
                            InlineKind::Strike => {
                                rect.y += rect.size.height * 0.52;
                                rect.size.height = 1.5;
                                colors.text
                            }
                            InlineKind::Link(_)
                                if ui.input().focus() == Some(self.root())
                                    && !self.reading_focused()
                                    && self.link.as_ref() == Some(&inline.source) =>
                            {
                                marks.marks.push((rect, colors.selection));
                                rect.y += rect.size.height - 2.;
                                rect.size.height = 2.;
                                colors.focus
                            }
                            InlineKind::Link(_) => {
                                rect.y += rect.size.height - 1.;
                                rect.size.height = 1.;
                                colors.accent
                            }
                            InlineKind::Code => colors.code_surface,
                            _ => continue,
                        };
                        marks.marks.push((rect, color));
                    }
                }
                if anchor.byte != focus.byte {
                    for rect in shaped.selection(anchor, focus) {
                        marks.marks.push((rect, colors.selection));
                    }
                }
                if show_caret {
                    let mut caret = shaped.caret(focus);
                    if let Some(composition) = &self.composition {
                        for mut rect in shaped.selection(
                            Caret::at(projection::display(block, composition.range.start)),
                            Caret::at(projection::display(block, composition.range.end)),
                        ) {
                            rect.y += rect.size.height - 2.;
                            rect.size.height = 2.;
                            marks.marks.push((rect, colors.emphasis));
                        }
                    }
                    marks.marks.push((caret, colors.emphasis));
                    let padding = style.block(&block.kind, viewport.width).0.padding;
                    caret.x += origin.x + padding.left;
                    caret.y += origin.y + padding.top + self.list.row_top(key).unwrap() as f32;
                    self.caret_origin = [origin.x, origin.y];
                    self.caret = Some(caret);
                }
            }
            if let Some(Shape::Table(table)) = shape {
                table.update(ui, row, block, self, key, marks);
            } else {
                let entity = ui.world.children(row).next().unwrap();
                let (_, size, color, background) = style.block(&block.kind, viewport.width);
                if matches!(block.kind, Kind::Quote | Kind::Code | Kind::Mermaid) {
                    fill(ui, row, background);
                }
                ui.world.set_style(entity, TextStyle::SIZE, size).unwrap();
                ui.world.set_style(entity, TextStyle::COLOR, color).unwrap();
                decorate(ui, entity, marks);
            }
        }
        Ok(())
    }
}

fn decorate(ui: &mut Ui, entity: Entity, marks: Decorations) {
    if marks.marks.is_empty() {
        if ui
            .world
            .resolve(entity, TextStyle::DECORATIONS)
            .is_some_and(|resolved| resolved.source == syna_world::Source::Styled(entity))
        {
            ui.world.clear(entity, TextStyle::DECORATIONS).unwrap();
        }
    } else {
        ui.world
            .set_style(entity, TextStyle::DECORATIONS, marks)
            .unwrap();
    }
}
