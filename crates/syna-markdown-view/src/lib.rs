//! A document view mounted into a caller-owned UI. Supply fonts before resizing.
extern crate alloc;
mod accessibility;
#[cfg(feature = "declarative")]
mod declarative;
mod editing;
mod projection;
mod services;
mod table;
use alloc::collections::BTreeMap;
use core::ops::Range;
use table::{Shape, TableLayout};

use editing::Snapshot;
use syna::{
    core::Decorations,
    edit::{
        Caret, Change, Composition, History, Selection, Shaped, next_boundary, previous_boundary,
    },
    prelude::*,
    text::{FaceStyle, StyledRange},
};
use syna_markdown::{Block, Document, InlineKind, Kind};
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
            Kind::Code => (15., 12., 12., colors.code_text, colors.code_surface),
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
    if block.kind == Kind::Code {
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
    catalog: Option<alloc::sync::Arc<syna::l10n::Catalog>>,
    reading_focus: Option<syna::a11y::NodeId>,
    list: KeyedList,
    style: DocumentStyle,
    viewport: Size,
    pending_scroll: f64,
    heights: Vec<f32>,
    document: Document,
    indices: BTreeMap<u64, usize>,
    keys: Vec<u64>,
    next: u64,
    headings: Vec<(usize, f64)>,
    #[cfg(feature = "declarative")]
    outputs: Option<(Signal<f32>, Signal<bool>)>,
    state: Snapshot,
    history: History<Snapshot>,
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
            .insert(list.root.0, syna::input::Interactive::default())
            .unwrap();
        let mut view = Self {
            semantic_revision: 0,
            font_revision: ui.layout.font_revision(),
            catalog: None,
            reading_focus: None,
            style: DocumentStyle::resolve(ui, list.root.0),
            list,
            heights: vec![],
            viewport: Size::default(),
            pending_scroll: 0.,
            document: Document::parse(""),
            indices: BTreeMap::new(),
            keys: vec![],
            next: 10,
            headings: vec![],
            #[cfg(feature = "declarative")]
            outputs: None,
            state: Snapshot::new(&source),
            history: History::default(),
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
            .command_target::<syna::edit::Edit>()
            .after_layout();
        view.reconcile(ui, Document::parse(source));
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
    pub fn headings(&self) -> &[(usize, f64)] {
        &self.headings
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
        self.reading_focus = None;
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
        self.semantic_revision += 1;
        self.document = document;
        if self.viewport.width > 0. {
            self.reflow(ui, true);
        }
    }
    pub fn resize(&mut self, ui: &mut Ui, size: Size) {
        if self.viewport == size {
            return;
        }
        let keep_caret = self.caret.is_some();
        let first = self.viewport.width == 0.;
        let changed = self.viewport.width != size.width;
        self.viewport = size;
        if changed {
            self.heights.fill(0.);
            self.reflow(ui, first);
        } else {
            self.list.resize(size, |_| unreachable!());
        }
        if first && self.pending_scroll != 0. && self.viewport.width > 0. {
            self.list.apply(ListAction::Scroll(core::mem::take(
                &mut self.pending_scroll,
            )));
        }
        if keep_caret {
            self.reveal_caret(ui);
        }
    }
    fn reflow(&mut self, ui: &mut Ui, rebuild: bool) {
        let viewport = self.viewport;
        let mut offset = 0.;
        self.headings.clear();
        let heights = &mut self.heights;
        for (index, block) in self.document.blocks.iter().enumerate() {
            if matches!(block.kind, Kind::Heading(_)) {
                self.headings.push((index, offset));
            }
            if heights[index] == 0. {
                heights[index] = self.style.height(ui, block, viewport);
            }
            offset += f64::from(heights[index]);
        }
        if rebuild {
            self.list
                .replace(self.keys.iter().copied().zip(heights.iter().copied()));
        }
        self.list
            .resize(viewport, |key| heights[self.indices[&key]]);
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
        if let Some(&(_, top)) = self.headings.get(index) {
            self.list.apply(ListAction::Scroll(top - self.offset()));
        }
    }
    pub fn section(&mut self, forward: bool) {
        let offset = self.offset();
        let index = if forward {
            self.headings
                .partition_point(|&(_, top)| top <= offset + 0.5)
        } else {
            self.headings
                .partition_point(|&(_, top)| top < offset - 0.5)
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
    /// Commit token bindings before resolving document metrics and paint.
    pub fn update(&mut self, ui: &mut Ui) -> Result<(), syna::world::BindingError> {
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
            self.heights.fill(0.);
            self.reflow(ui, true);
            if self.caret.is_some() {
                self.reveal_caret(ui);
            }
        }
        fill(ui, self.root(), colors.surface);
        let viewport = self.viewport;
        self.list.reconcile(ui, |ui, key| {
            let block = &self.document.blocks[self.indices[&key]];
            let (layout, ..) = style.block(&block.kind, viewport.width);
            let row = ui.container(layout);
            if matches!(block.kind, Kind::Table { .. }) {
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
                table.update(ui, row, block, style, viewport.width, marks);
            } else {
                let entity = ui.world.children(row).next().unwrap();
                let (_, size, color, background) = style.block(&block.kind, viewport.width);
                if matches!(block.kind, Kind::Quote | Kind::Code) {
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
            .is_some_and(|resolved| resolved.source == syna::world::Source::Styled(entity))
        {
            ui.world.clear(entity, TextStyle::DECORATIONS).unwrap();
        }
    } else {
        ui.world
            .set_style(entity, TextStyle::DECORATIONS, marks)
            .unwrap();
    }
}
