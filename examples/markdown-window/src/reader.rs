use accesskit::{
    Action, ActionData, Node, NodeId, Role, TextPosition, TextSelection, Tree, TreeUpdate,
};
use alloc::sync::Arc;
use core::time::Duration;
use syna::edit::{Caret, Clipboard, Edit, Movement, Operation, UnicodeSegmentation};
use syna::{animation::Timing, extract::VisualRole, render::Presentation};
use syna::{extract::Extractor, prelude::*, scene::Transaction, text::Text};
use syna_markdown::{InlineKind, Kind};
use syna_markdown_view::MarkdownView;

const FOOTER: f32 = 64.;
pub(crate) fn fonts() -> Text {
    let data: [Arc<[u8]>; 6] = [
        dejavu::sans::regular().into(),
        dejavu::sans::bold().into(),
        dejavu::sans::oblique().into(),
        dejavu::sans::bold_oblique().into(),
        epaint_default_fonts::HACK_REGULAR.into(),
        epaint_default_fonts::NOTO_EMOJI_REGULAR.into(),
    ];
    Text::new(data, 2 * 1024 * 1024).unwrap()
}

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
fn label(ui: &mut Ui, parent: Container, text: &str, size: f32, color: u32) -> Entity {
    let entity = parent.label(ui, text).0;
    ui.world.set_style(entity, TextStyle::SIZE, size).unwrap();
    ui.world.set_style(entity, TextStyle::COLOR, color).unwrap();
    entity
}
fn short_title(title: &str) -> String {
    let mut short = title.chars().take(23).collect::<String>();
    if short.len() < title.len() {
        short.push('…');
    }
    short
}
struct SystemClipboard(Option<arboard::Clipboard>);
impl SystemClipboard {
    fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.0.is_none() {
            self.0 = arboard::Clipboard::new().ok();
        }
        self.0.as_mut()
    }
}
impl Clipboard for SystemClipboard {
    fn read(&mut self) -> Option<String> {
        self.clipboard()?.get_text().ok()
    }
    fn write(&mut self, text: &str) -> bool {
        self.clipboard()
            .is_some_and(|clipboard| clipboard.set_text(text).is_ok())
    }
}
fn columns(side: f32) -> Grid {
    Grid::new(
        [Track::Fixed(side), Track::Fraction(1.)],
        [Track::Fraction(1.)],
    )
}
const DOCUMENT: NodeId = NodeId(1);
const EDITOR: NodeId = NodeId(6);
const TABLE_PART: u64 = 1 << 58;
const TABLE_TEXT: u64 = 1 << 57;
const TABLE_ROW: u64 = 1 << 56;
const CELL_BITS: u32 = 28;
const CELL_MASK: u64 = (1 << CELL_BITS) - 1;

fn cell_id(key: u64, index: usize) -> NodeId {
    NodeId(TABLE_PART | (key << CELL_BITS) | index as u64)
}

fn cell_text(id: NodeId) -> NodeId {
    NodeId(id.0 | TABLE_TEXT)
}

fn cell_position(id: NodeId) -> Option<(u64, usize)> {
    if id.0 & TABLE_PART == 0 || id.0 & TABLE_ROW != 0 {
        return None;
    }
    Some((
        (id.0 & !(TABLE_PART | TABLE_TEXT)) >> CELL_BITS,
        (id.0 & CELL_MASK) as usize,
    ))
}
const STATIC: u64 = 1 << 60;
const LINE: u64 = 1 << 59;
const RUN: u64 = 1 << 61;
const LINK: u64 = 1 << 62;
fn link_id(key: u64, index: usize) -> NodeId {
    NodeId(LINK | (key << 24) | index as u64)
}
fn lengths(text: &str) -> Vec<u8> {
    let mut result = Vec::new();
    for cluster in text.graphemes(true) {
        if let Ok(length) = u8::try_from(cluster.len()) {
            result.push(length);
        } else {
            result.extend(cluster.chars().map(|character| character.len_utf8() as u8));
        }
    }
    result
}
fn text_run(text: &str) -> Node {
    let mut run = Node::new(Role::TextRun);
    run.set_value(text);
    let characters = lengths(text);
    let mut words = Vec::new();
    let mut remaining = characters.as_slice();
    let mut bytes = 0;
    for (offset, word) in text.split_word_bound_indices() {
        let end = offset + word.len();
        let mut count = 0;
        while bytes < end && !remaining.is_empty() {
            bytes += remaining[0] as usize;
            remaining = &remaining[1..];
            count += 1;
            if count == u8::MAX {
                words.push(count);
                count = 0;
            }
        }
        if count > 0 {
            words.push(count);
        }
    }
    run.set_character_lengths(characters);
    run.set_word_lengths(words);
    run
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

fn animate(ui: &mut Ui, entity: Entity) {
    let timing = Some(Timing::millis(240));
    ui.world
        .insert(
            entity,
            Transitions(Animate {
                offset: timing,
                opacity: timing,
                color: timing,
            }),
        )
        .unwrap();
}
pub struct Reader {
    #[cfg(feature = "inspect")]
    pub history: Option<syna::inspect::History>,
    pub presentation: Presentation,
    live: bool,
    pub ui: Ui,
    root: Container,
    theme_button: Container,
    type_button: Container,
    dark: bool,
    large: bool,
    grid: Container,
    sidebar: Container,
    button: Container,
    pub view: MarkdownView,
    toggle: Container,
    caption: Entity,
    clipboard: SystemClipboard,
    pub external: Option<String>,
    pub extractor: Extractor,
    size: Size,
    side: f32,
    outline: Vec<(usize, Entity)>,
    outline_range: core::ops::Range<usize>,
    reading_focus: Option<NodeId>,
}
impl Reader {
    pub fn new(source: String) -> Self {
        let mut ui = Ui::default();
        ui.layout.set_text(fonts(), 1.);
        let root = ui.container(Stack::default());

        let grid = root.child(&mut ui, columns(0.));
        let sidebar = grid.child(
            &mut ui,
            Flex {
                padding: Insets {
                    top: 40.,
                    left: 22.,
                    right: 12.,
                    bottom: 0.,
                },
                gap: 19.,
                ..Default::default()
            },
        );

        let view = MarkdownView::mount(&mut ui, grid, source);
        ui.world
            .set(
                view.root(),
                Attached::<GridPlacement>::VALUE,
                GridPlacement::cell(0, 1),
            )
            .unwrap();
        let controls = root.child(&mut ui, Absolute::default());
        let mut control =
            |text: &str, left: Option<f32>, right: Option<f32>, width: f32, size: f32| {
                let part = controls.child(
                    &mut ui,
                    Flex {
                        justify: Justify::Center,
                        align: Align::Center,
                        ..Default::default()
                    },
                );
                ui.world
                    .set(
                        part.0,
                        Attached::<AbsolutePlacement>::VALUE,
                        AbsolutePlacement {
                            left,
                            right,
                            bottom: Some(14.),
                            width: Some(width),
                            height: Some(40.),
                            ..Default::default()
                        },
                    )
                    .unwrap();
                let caption = label(&mut ui, part, text, size, Colors::LIGHT.surface);
                (part, caption)
            };
        let (button, _) = control("↑", None, Some(14.), 40., 22.);
        let (toggle, caption) = control("Edit", None, Some(60.), 76., 15.);
        let (theme_button, _) = control("Theme", Some(14.), None, 82., 15.);
        let (type_button, _) = control("Aa", Some(102.), None, 48., 16.);
        animate(&mut ui, toggle.0);
        // Keep the caption legible when the theme changes.
        ui.world
            .bind(caption, TextStyle::COLOR, move |context| {
                context.property(root.0, Theme::SURFACE)
            })
            .unwrap();
        Self {
            #[cfg(feature = "inspect")]
            history: None,
            presentation: Presentation::default(),
            live: false,
            root,
            theme_button,
            type_button,
            dark: false,
            large: false,
            ui,
            grid,
            sidebar,
            button,
            toggle,
            caption,
            view,
            clipboard: SystemClipboard(None),
            external: None,
            extractor: Extractor::default(),
            size: Size::default(),
            side: 0.,
            outline: vec![],
            outline_range: 0..0,
            reading_focus: None,
        }
    }
    pub fn switch_colors(&mut self) {
        #[cfg(feature = "inspect")]
        if let Some(history) = &mut self.history {
            history.action = "palette";
        }
        self.dark = !self.dark;
        let preset = if self.dark {
            Colors::DARK
        } else {
            Colors::LIGHT
        };
        preset.apply(&mut self.ui.world).unwrap();
    }
    pub fn switch_type(&mut self) {
        #[cfg(feature = "inspect")]
        if let Some(history) = &mut self.history {
            history.action = "text scale";
        }
        self.large = !self.large;
        self.ui
            .world
            .set_theme(Theme::SCALE, Some(if self.large { 1.25 } else { 1. }))
            .unwrap();
    }
    fn style_chrome(&mut self, colors: Colors) {
        fill(&mut self.ui, self.root.0, colors.surface);
        fill(&mut self.ui, self.sidebar.0, colors.panel);
        for (part, background, foreground) in [
            (self.button, colors.accent, colors.surface),
            (self.toggle, colors.text, colors.surface),
            (self.theme_button, colors.panel, colors.text),
            (
                self.type_button,
                if self.large {
                    colors.accent
                } else {
                    colors.panel
                },
                if self.large {
                    colors.surface
                } else {
                    colors.text
                },
            ),
        ] {
            fill(&mut self.ui, part.0, background);
            if part == self.toggle {
                continue;
            }
            let label = self.ui.world.children(part.0).next().unwrap();
            self.ui
                .world
                .set_style(label, TextStyle::COLOR, foreground)
                .unwrap();
        }
    }
    pub fn edit(&mut self, operation: Operation) -> bool {
        self.reading_focus = None;
        #[cfg(feature = "inspect")]
        if let Some(history) = &mut self.history {
            history.action = match &operation {
                Command::Custom(Edit::Insert(_)) => "insert",
                Command::Custom(Edit::Newline) => "newline",
                Command::Custom(Edit::Backspace) => "backspace",
                Command::Undo => "undo",
                Command::Redo => "redo",
                Command::Paste => "paste",
                _ => "command",
            };
        }
        self.view.focus(&mut self.ui);
        self.view
            .command(&mut self.ui, operation, &mut self.clipboard)
    }
    pub fn toggle(&mut self) {
        self.reading_focus = None;
        if !self.view.editing()
            && self.view.selection() == (Caret::default(), Caret::default())
            && self.offset() > 0.
        {
            self.view.point(&mut self.ui, [0., 0.], false);
        }
        self.view.set_editing(&mut self.ui, !self.view.editing());
    }
    pub fn activate(&mut self) {
        if self.reading_focus.is_some() {
            return;
        }
        let Some(url) = self.view.destination() else {
            return;
        };
        if let Some(fragment) = url.strip_prefix('#') {
            let heading = self.view.document().headings().position(|(_, block)| {
                block
                    .text
                    .to_lowercase()
                    .split_whitespace()
                    .collect::<Vec<_>>()
                    .join("-")
                    == fragment
            });
            if let Some(index) = heading {
                self.focus_heading(index);
            }
        } else {
            self.external = Some(url.to_owned());
        }
    }
    pub fn drag(&mut self, point: [f32; 2], extend: bool) {
        self.reading_focus = None;
        if extend && point[1] < 0. {
            self.scroll(-20.);
        }
        if extend && point[1] > self.size.height - FOOTER {
            self.scroll(20.);
        }
        let local = [
            (point[0] - self.side).clamp(0., (self.size.width - self.side - 1.).max(0.)),
            point[1].clamp(0., (self.size.height - FOOTER - 1.).max(0.)),
        ];
        self.view.point(&mut self.ui, local, extend);
    }
    pub fn focus_link(&mut self, reverse: bool) {
        self.reading_focus = None;
        self.view.focus(&mut self.ui);
        self.view.focus_link(&mut self.ui, reverse);
    }
    fn focus_heading(&mut self, index: usize) {
        self.view.jump(index);
        let block = self.view.headings()[index].0;
        self.reading_focus = Some(NodeId(STATIC | self.view.key(block)));
    }
    pub fn focus_visible_text(&mut self) {
        self.reading_focus = self
            .view
            .list()
            .semantics(|_| String::new())
            .items
            .iter()
            .find(|item| {
                !self.view.document().blocks[item.index]
                    .text
                    .trim()
                    .is_empty()
            })
            .map(|item| NodeId(STATIC | item.key));
    }

    fn table_size(&self, key: u64) -> Option<(usize, usize)> {
        let blocks = &self.view.document().blocks;
        let index = (0..blocks.len()).find(|&index| self.view.key(index) == key)?;
        match &blocks[index].kind {
            Kind::Table { alignments, cells } => Some((alignments.len(), cells.len())),
            _ => None,
        }
    }

    fn reveal_cell(&mut self, key: u64, index: usize) {
        let Some(top) = self.view.list().row_top(key) else {
            return;
        };
        let Some((rect, _)) = self
            .view
            .list()
            .mounted(key)
            .and_then(|grid| self.ui.world.children(grid).nth(index))
            .and_then(|cell| self.ui.layout.geometry(cell))
        else {
            self.scroll(top as f32);
            return;
        };
        let height = self.size.height - FOOTER;
        if rect.y < 0. || rect.size.height > height {
            self.scroll(rect.y);
        } else if rect.y + rect.size.height > height {
            self.scroll(rect.y + rect.size.height - height);
        }
    }

    /// Horizontal arrows enter the grid and follow row-major reading order.
    /// Once inside, vertical arrows keep the column until the table ends.
    pub fn step_table(&mut self, movement: Movement) -> bool {
        let Some(focus) = self.reading_focus else {
            return false;
        };
        let (key, current) = if let Some((key, index)) = cell_position(focus) {
            (key, Some(index))
        } else if focus.0 & STATIC != 0 && matches!(movement, Movement::Left | Movement::Right) {
            (focus.0 ^ STATIC, None)
        } else {
            return false;
        };
        let Some((columns, count)) = self.table_size(key) else {
            return false;
        };
        let next = match (current, movement) {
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
            self.reveal_cell(key, index);
        } else {
            self.step_reading_focus(matches!(movement, Movement::Right | Movement::Down));
        }
        true
    }

    // A pixel step can stay in a tall paragraph or skip several short rows.
    // Use the focused key even at the bottom, where scrolling is clamped.
    pub fn step_reading_focus(&mut self, forward: bool) {
        let blocks = &self.view.document().blocks;
        let visible = self.view.list().semantics(|_| String::new());
        let Some(first) = visible.items.first() else {
            return;
        };
        let current = visible.items.iter().find(|item| {
            self.reading_focus == Some(NodeId(STATIC | item.key))
                || self
                    .reading_focus
                    .and_then(cell_position)
                    .is_some_and(|(key, _)| key == item.key)
                || (self.reading_focus.is_none()
                    && self
                        .view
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
            let key = self.view.key(index);
            self.reading_focus = Some(NodeId(STATIC | key));
            if let Some(top) = self.view.list().row_top(key) {
                self.scroll(top as f32);
            }
        }
    }
    pub fn scroll(&mut self, delta: f32) {
        self.view.scroll(delta);
    }
    pub fn page(&mut self, delta: f32) {
        self.view.page(delta);
    }
    pub fn section(&mut self, forward: bool) {
        self.view.section(forward);
    }
    fn offset(&self) -> f64 {
        self.view.offset()
    }
    pub fn resize(&mut self, size: Size) {
        if self.size == size {
            return;
        }

        let changed = self.size.width != size.width;
        self.size = size;
        if changed {
            self.side = if size.width >= 740. { 224. } else { 0. };
            self.ui
                .world
                .set(
                    self.grid.0,
                    LayoutStyle::CONTAINER,
                    columns(self.side).into(),
                )
                .unwrap();
        }
        self.view.resize(
            &mut self.ui,
            Size {
                width: size.width - self.side,
                height: (size.height - FOOTER).max(1.),
            },
        );
    }
    fn clear_outline(&mut self) {
        for (_, entity) in self.outline.drain(..) {
            self.ui.world.despawn(entity);
        }
        self.outline_range = 0..0;
    }
    fn update_outline(&mut self, colors: Colors) {
        let offset = self.offset();
        let active = self
            .view
            .headings()
            .partition_point(|&(_, top)| top <= offset + 0.5)
            .saturating_sub(1);
        let count = if self.side > 0. {
            ((self.size.height - 90.) / 40.) as usize
        } else {
            0
        };
        let start = active
            .saturating_sub(count / 2)
            .min(self.view.headings().len().saturating_sub(count));
        let range = start..(start + count).min(self.view.headings().len());
        if self.outline_range != range
            || self.outline.iter().any(|&(index, entity)| {
                let title = &self.view.document().blocks[self.view.headings()[index].0].text;
                self.ui
                    .world
                    .get::<Label>(entity)
                    .is_none_or(|label| label.text() != short_title(title))
            })
        {
            self.clear_outline();
            self.outline_range = range.clone();
            for index in range {
                let block = &self.view.document().blocks[self.view.headings()[index].0];
                let title = short_title(&block.text);
                let entity = label(&mut self.ui, self.sidebar, &title, 14., colors.text);
                self.ui
                    .world
                    .set(entity, TextStyle::SINGLE_LINE, true)
                    .unwrap();
                // Keep one stable anchor for text runs. Fade the ink directly
                // to avoid a separate full-surface layer per inactive heading.
                self.ui
                    .world
                    .set_style(entity, PaintStyle::GROUP_OPACITY, 1.)
                    .unwrap();
                animate(&mut self.ui, entity);
                self.outline.push((index, entity));
            }
        }
        for &(index, entity) in &self.outline {
            self.ui
                .world
                .set_style(
                    entity,
                    PaintStyle::OFFSET,
                    [if index == active { 9. } else { 0. }, 0.],
                )
                .unwrap();
            self.ui
                .world
                .set_style(
                    entity,
                    TextStyle::COLOR,
                    if index == active {
                        colors.emphasis
                    } else {
                        (colors.text & !255) | ((colors.text & 255) * 78 / 100)
                    },
                )
                .unwrap();
        }
    }
    fn displayed(&self, entity: Entity) -> Option<Rect> {
        let id = self.extractor.id(entity, VisualRole::Group)?;
        if self.live {
            self.presentation.bounds(id)
        } else {
            self.extractor.scene().visible_bounds(id)
        }
    }
    fn hit(&self, entity: Entity, [x, y]: [f32; 2]) -> bool {
        self.displayed(entity).is_some_and(|rect| {
            x >= rect.x
                && x < rect.x + rect.size.width
                && y >= rect.y
                && y < rect.y + rect.size.height
        })
    }
    pub fn click(&mut self, point: [f32; 2]) -> bool {
        if self.ui.input().contains_point(self.theme_button.0, point) {
            self.switch_colors();
        } else if self.ui.input().contains_point(self.type_button.0, point) {
            self.switch_type();
        } else if self.hit(self.toggle.0, point) {
            self.toggle();
        } else if self.ui.input().contains_point(self.button.0, point) {
            self.scroll(-f32::MAX);
        } else if let Some(&(index, _)) = self
            .outline
            .iter()
            .find(|(_, entity)| self.hit(*entity, point))
        {
            self.focus_heading(index);
        } else if point[0] >= self.side && point[1] < self.size.height - FOOTER {
            self.drag(point, false);
            return true;
        }
        false
    }
    pub fn frame(&mut self) -> Option<Transaction> {
        self.frame_stats().0
    }

    fn frame_stats(&mut self) -> (Option<Transaction>, syna::core::FrameStats) {
        self.frame_at(Duration::ZERO, true)
    }
    pub fn frame_at(
        &mut self,
        now: Duration,
        reduced: bool,
    ) -> (Option<Transaction>, syna::core::FrameStats) {
        #[cfg(feature = "inspect")]
        if let Some(history) = &mut self.history {
            history
                .diagnostics
                .begin(&self.ui.world, &mut self.ui.layout);
        }
        self.ui.reduced_motion = reduced;
        self.ui
            .world
            .set_style(
                self.toggle.0,
                PaintStyle::GROUP_OPACITY,
                if self.view.editing() { 1. } else { 0.88 },
            )
            .unwrap();
        self.ui
            .world
            .set_style(
                self.toggle.0,
                PaintStyle::OFFSET,
                [0., if self.view.editing() { -9. } else { 0. }],
            )
            .unwrap();
        self.view.update(&mut self.ui).unwrap();
        let colors = Colors::resolve(&self.ui.world, self.root.0);
        self.style_chrome(colors);
        self.update_outline(colors);
        self.ui
            .world
            .set(
                self.caption,
                Label::TEXT,
                if self.view.editing() {
                    "View".into()
                } else {
                    "Edit".into()
                },
            )
            .unwrap();
        let stats = self
            .ui
            .update(
                Rect {
                    size: self.size,
                    ..Default::default()
                },
                now,
            )
            .unwrap();
        let transaction = self
            .extractor
            .extract_at(&self.ui.world, &self.ui.layout, &stats, now, reduced)
            .unwrap();
        #[cfg(feature = "inspect")]
        if let Some(history) = &mut self.history {
            let subject = Self::inspection_subject(&self.view, &self.ui.world);
            history.capture_frame(
                &self.ui.world,
                subject,
                &self.ui.layout,
                &stats,
                &self.extractor,
                transaction.as_ref(),
            );
        }
        (transaction, stats)
    }
    #[cfg(feature = "inspect")]
    pub fn inspection_subject(view: &MarkdownView, world: &World) -> syna::inspect::Subject {
        let byte = view.display_selection().1.byte;
        let blocks = &view.document().blocks;
        let index = blocks
            .partition_point(|block| block.source.start <= byte)
            .saturating_sub(1);
        let block = blocks.get(index).map(|_| view.key(index));
        let label = block
            .and_then(|key| view.list().mounted(key))
            .and_then(|row| world.children(row).next());
        syna::inspect::Subject {
            block,
            label,
            bytes: view.source().len_bytes(),
        }
    }
    pub fn watch_controls(&mut self) {
        self.live = true;
        self.presentation.watch(
            core::iter::once(self.toggle.0)
                .chain(self.outline.iter().map(|&(_, entity)| entity))
                .filter_map(|entity| self.extractor.id(entity, VisualRole::Group)),
        );
    }
    fn screen(rect: syna::Rect, scale: f64) -> accesskit::Rect {
        accesskit::Rect {
            x0: f64::from(rect.x) * scale,
            y0: f64::from(rect.y) * scale,
            x1: f64::from(rect.x + rect.size.width) * scale,
            y1: f64::from(rect.y + rect.size.height) * scale,
        }
    }
    pub fn tree(&self, scale: f64) -> TreeUpdate {
        let mut nodes = vec![];
        let mut window = Node::new(Role::Window);
        window.set_label("Reading room");
        let editing = self.view.editing();
        let document_id = self.document_id();
        let mut focus = document_id;
        let mut document = Node::new(if editing {
            Role::MultilineTextInput
        } else {
            Role::Document
        });
        document.set_label(if editing {
            "Markdown source"
        } else {
            "Markdown document"
        });
        let list = self.view.list().semantics(|_| String::new());
        document.set_bounds(Self::screen(
            Rect {
                x: self.side,
                y: 0.,
                size: list.viewport,
            },
            scale,
        ));
        for action in [
            Action::Focus,
            Action::SetTextSelection,
            Action::ScrollUp,
            Action::ScrollDown,
        ] {
            document.add_action(action);
        }
        let bounds = |index: usize| {
            let item = list
                .items
                .get(index.checked_sub(list.items.first()?.index)?)?;
            Some(Self::screen(
                Rect {
                    x: self.side,
                    ..item.bounds
                },
                scale,
            ))
        };
        if editing {
            self.editor_text(&mut document, &mut nodes, bounds);
        } else {
            focus = self.reading_text(&mut document, &mut nodes, bounds, scale);
        }
        let controls = self.control_update(scale, focus);
        for (id, node) in controls.nodes {
            if id != NodeId(3) {
                window.push_child(id);
            }
            nodes.push((id, node));
        }
        for (id, control, description) in [
            (
                NodeId(4),
                self.theme_button,
                if self.dark {
                    "Use light theme"
                } else {
                    "Use dark theme"
                },
            ),
            (
                NodeId(5),
                self.type_button,
                if self.large {
                    "Use normal text"
                } else {
                    "Use larger text"
                },
            ),
        ] {
            let mut node = Node::new(Role::Button);
            node.set_label(description);
            node.add_action(Action::Click);
            node.set_bounds(Self::screen(
                self.ui.layout.geometry(control.0).unwrap().0,
                scale,
            ));
            window.push_child(id);
            nodes.push((id, node));
        }
        window.push_child(document_id);
        let mut button = Node::new(Role::Button);
        button.set_label("Back to top");
        button.add_action(Action::Click);
        button.set_bounds(Self::screen(
            self.ui.layout.geometry(self.button.0).unwrap().0,
            scale,
        ));
        window.push_child(NodeId(2));
        window.push_child(NodeId(3));
        nodes.extend([
            (NodeId(2), button),
            (document_id, document),
            (NodeId(0), window),
        ]);
        TreeUpdate {
            nodes,
            tree: Some(Tree::new(NodeId(0))),
            focus,
        }
    }

    // Presentation ticks only move the outline and toggle. Avoid re-segmenting
    // every line of a long document on each animation frame.
    pub fn control_update(&self, scale: f64, focus: NodeId) -> TreeUpdate {
        let mut nodes = Vec::new();
        for &(index, entity) in &self.outline {
            let id = NodeId(self.view.key(self.view.headings()[index].0) | (1 << 63));
            let mut node = Node::new(Role::Button);
            node.set_label(
                self.view.document().blocks[self.view.headings()[index].0]
                    .text
                    .as_str(),
            );
            node.add_action(Action::Click);
            node.set_bounds(Self::screen(
                self.displayed(entity).unwrap_or_default(),
                scale,
            ));
            nodes.push((id, node));
        }
        let mut toggle = Node::new(Role::Button);
        toggle.set_label(if self.view.editing() {
            "View document"
        } else {
            "Edit document"
        });
        toggle.set_bounds(Self::screen(
            self.displayed(self.toggle.0).unwrap_or_default(),
            scale,
        ));
        toggle.add_action(Action::Click);
        nodes.push((NodeId(3), toggle));
        TreeUpdate {
            nodes,
            tree: None,
            focus,
        }
    }

    fn editor_text(
        &self,
        document: &mut Node,
        nodes: &mut Vec<(NodeId, Node)>,
        bounds: impl Fn(usize) -> Option<accesskit::Rect>,
    ) {
        let blocks = &self.view.document().blocks;
        let (start, end) = self.view.display_selection();
        // The rendered projection changes as syntax is revealed. Keep AX offsets
        // stable in the editable source, including pending IME text.
        let source = self.view.document().source();
        document.set_value(source);
        document.add_action(Action::ReplaceSelectedText);
        let mut endpoints = [TextPosition {
            node: NodeId(LINE),
            character_index: 0,
        }; 2];
        for (index, (offset, line)) in source_lines(source).enumerate() {
            let id = NodeId(LINE | index as u64);
            let mut run = text_run(line);
            let block = blocks
                .partition_point(|block| block.source.start <= offset)
                .saturating_sub(1);
            if let Some(rect) = bounds(block) {
                run.set_bounds(rect);
            }
            for (endpoint, position) in endpoints.iter_mut().zip([start, end]) {
                if (offset..=offset + line.len()).contains(&position.byte) {
                    *endpoint = TextPosition {
                        node: id,
                        character_index: lengths(&line[..position.byte - offset]).len(),
                    };
                }
            }
            document.push_child(id);
            nodes.push((id, run));
        }
        let [anchor, focus] = endpoints;
        document.set_text_selection(TextSelection { anchor, focus });
    }

    fn reading_text(
        &self,
        document: &mut Node,
        nodes: &mut Vec<(NodeId, Node)>,
        bounds: impl Fn(usize) -> Option<accesskit::Rect>,
        scale: f64,
    ) -> NodeId {
        let blocks = &self.view.document().blocks;
        let (start, end) = self.view.display_selection();
        let mut focus = DOCUMENT;
        let mut endpoints = [None, None];
        for (index, block) in blocks.iter().enumerate() {
            let key = self.view.key(index);
            let mut node = Node::new(match block.kind {
                Kind::Heading(_) => Role::Heading,
                Kind::Item { .. } => Role::ListItem,
                Kind::Code => Role::Code,
                // Plain paragraphs should be consecutive static text stops,
                // without an extra unnamed group around each one.
                _ => Role::GenericContainer,
            });
            if let Kind::Heading(level) = block.kind {
                node.set_level(level as usize);
            }
            let run_id = NodeId(RUN | key);
            let mut text = block.text.clone();
            if index + 1 < blocks.len() && !text.ends_with('\n') {
                text.push('\n');
            }
            let mut run = text_run(&text);
            let (anchor, caret) = self.view.selection_in(index);
            for (endpoint, (position, local)) in
                endpoints.iter_mut().zip([(start, anchor), (end, caret)])
            {
                if (block.source.start..=block.source.end).contains(&position.byte) {
                    *endpoint = Some(TextPosition {
                        node: run_id,
                        character_index: lengths(&block.text[..local.byte]).len(),
                    });
                }
            }
            if let Kind::Table { alignments, cells } = &block.kind {
                let id = NodeId(STATIC | key);
                // accesskit_macos 0.22.2 maps both Table and Grid to AXTable,
                // but only Grid enables accessibilityRows. It enumerates items,
                // so use TreeItem (AXRow) in place of Row on that adapter.
                let mut table = Node::new(if cfg!(target_os = "macos") {
                    Role::Grid
                } else {
                    Role::Table
                });
                table.set_read_only();
                table.set_column_count(alignments.len());
                table.set_row_count(cells.len().div_ceil(alignments.len()));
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
                    .view
                    .list()
                    .mounted(key)
                    .into_iter()
                    .flat_map(|grid| self.ui.world.children(grid));
                for (row_index, row_cells) in cells.chunks(alignments.len()).enumerate() {
                    let row_id = NodeId(TABLE_ROW | cell_id(key, row_index).0);
                    let mut row = Node::new(if cfg!(target_os = "macos") {
                        Role::TreeItem
                    } else {
                        Role::Row
                    });
                    row.set_row_index(row_index);
                    let mut row_bounds: Option<accesskit::Rect> = None;
                    for (column, cell) in row_cells.iter().enumerate() {
                        let cell_id = cell_id(key, row_index * alignments.len() + column);
                        let mut item = Node::new(if row_index == 0 {
                            Role::ColumnHeader
                        } else {
                            Role::Cell
                        });
                        item.set_row_index(row_index);
                        item.set_column_index(column);
                        let value = &block.text[cell.display.clone()];
                        item.set_value(value);
                        // AXCell is a container. VoiceOver needs a readable child.
                        // Leave the document's sole TextRun on the table.
                        let text_id = cell_text(cell_id);
                        let mut text = Node::new(Role::Label);
                        text.set_value(value);
                        if value.is_empty() {
                            text.set_label("Blank");
                        }
                        for target in [&mut item, &mut text] {
                            target.add_action(Action::Focus);
                            target.add_action(Action::ScrollIntoView);
                        }
                        item.push_child(text_id);
                        if self.reading_focus == Some(text_id) {
                            focus = text_id;
                        }
                        if let Some((rect, _)) = mounted
                            .next()
                            .and_then(|entity| self.ui.layout.geometry(entity))
                        {
                            let rect = Self::screen(rect, scale);
                            item.set_bounds(rect);
                            text.set_bounds(rect);
                            row_bounds =
                                Some(row_bounds.map_or(rect, |previous| previous.union(rect)));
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
                let label_id = NodeId(STATIC | key);
                let mut label = Node::new(Role::Label);
                label.set_value(block.text.as_str());
                label.add_action(Action::Focus);
                label.add_action(Action::ScrollIntoView);
                if self.reading_focus == Some(label_id) {
                    focus = label_id;
                }
                label.push_child(run_id);
                if let Some(rect) = bounds(index) {
                    node.set_bounds(rect);
                    label.set_bounds(rect);
                    run.set_bounds(rect);
                }
                node.push_child(label_id);
                nodes.extend([(run_id, run), (label_id, label)]);
            }
            for (inline_index, inline) in block.inline.iter().enumerate() {
                if let InlineKind::Link(destination) = &inline.kind {
                    let id = link_id(key, inline_index);
                    let mut link = Node::new(Role::Link);
                    link.set_label(&block.text[inline.display.clone()]);
                    link.set_url(destination.as_str());
                    if let Some(rect) = bounds(index) {
                        link.set_bounds(rect);
                    }
                    link.add_action(Action::Click);
                    node.push_child(id);
                    nodes.push((id, link));
                    if self.reading_focus.is_none()
                        && self.view.focused_link() == Some(&inline.source)
                    {
                        focus = id;
                    }
                }
            }
            document.push_child(NodeId(key));
            nodes.push((NodeId(key), node));
        }
        if let [Some(anchor), Some(focus)] = endpoints {
            document.set_text_selection(TextSelection { anchor, focus });
        }
        focus
    }

    fn document_id(&self) -> NodeId {
        if self.view.editing() {
            EDITOR
        } else {
            DOCUMENT
        }
    }
    fn accessible_caret(&self, position: TextPosition) -> Option<Caret> {
        let byte = |text: &str| -> Option<usize> {
            Some(
                lengths(text)
                    .get(..position.character_index)?
                    .iter()
                    .map(|&length| length as usize)
                    .sum(),
            )
        };
        let document = self.view.document();
        if self.view.editing() {
            let index = usize::try_from(position.node.0 ^ LINE).ok()?;
            let (offset, line) = source_lines(document.source()).nth(index)?;
            return Some(Caret::at(offset + byte(line)?));
        }
        let index = (0..document.blocks.len())
            .find(|&index| NodeId(RUN | self.view.key(index)) == position.node)?;
        let text = &document.blocks[index].text;
        if let Some(offset) = byte(text) {
            self.view.position(index, offset)
        } else if !text.ends_with('\n') && position.character_index == lengths(text).len() + 1 {
            self.view.position(index + 1, 0)
        } else {
            None
        }
    }
    pub fn request(&mut self, id: NodeId, action: Action, data: Option<ActionData>) {
        if id == self.document_id() {
            match (action, data) {
                (Action::SetTextSelection, Some(ActionData::SetTextSelection(selection))) => {
                    if let (Some(anchor), Some(focus)) = (
                        self.accessible_caret(selection.anchor),
                        self.accessible_caret(selection.focus),
                    ) {
                        self.edit(Command::Custom(Edit::Select { anchor, focus }));
                    }
                    return;
                }
                (Action::ReplaceSelectedText, Some(ActionData::Value(text)))
                    if self.view.editing() =>
                {
                    self.edit(Command::Custom(Edit::Insert(text.into())));
                    return;
                }
                _ => {}
            }
        }
        self.access(id, action)
    }
    pub fn access(&mut self, id: NodeId, action: Action) {
        if !self.view.editing()
            && matches!(action, Action::Focus | Action::ScrollIntoView)
            && let Some((key, index)) = cell_position(id)
            && self.table_size(key).is_some_and(|(_, count)| index < count)
        {
            if action == Action::Focus {
                self.view.focus(&mut self.ui);
                self.reading_focus = Some(cell_text(id));
            }
            self.reveal_cell(key, index);
            return;
        }
        match (id, action) {
            (_, Action::Focus) if id == self.document_id() => {
                self.reading_focus = None;
                self.view.focus(&mut self.ui);
            }
            (_, Action::Focus | Action::ScrollIntoView)
                if !self.view.editing() && id.0 & STATIC != 0 =>
            {
                let key = id.0 ^ STATIC;
                if let Some(top) = self.view.list().row_top(key) {
                    if action == Action::Focus {
                        self.view.focus(&mut self.ui);
                        self.reading_focus = Some(id);
                    }
                    if top < 0. || top >= f64::from(self.size.height - FOOTER) {
                        self.scroll(top as f32);
                    }
                }
            }
            (_, Action::ScrollDown | Action::ScrollUp) if id == self.document_id() => {
                self.page(if action == Action::ScrollDown {
                    1.
                } else {
                    -1.
                });
                if !self.view.editing() {
                    self.focus_visible_text();
                }
            }
            (NodeId(2), Action::Click) => {
                self.scroll(-f32::MAX);
                self.focus_visible_text();
            }
            (NodeId(3), Action::Click) => self.toggle(),
            (NodeId(4), Action::Click) => self.switch_colors(),
            (NodeId(5), Action::Click) => self.switch_type(),
            (_, Action::Click) if id.0 & LINK != 0 && !self.view.editing() => {
                for block in 0..self.view.document().blocks.len() {
                    let index = (id.0 & 0xffffff) as usize;
                    if id == link_id(self.view.key(block), index)
                        && self.view.select_link(block, index)
                    {
                        self.reading_focus = None;
                        self.activate();
                        break;
                    }
                }
            }
            (_, Action::Click) => {
                if let Some(&(index, _)) = self.outline.iter().find(|(index, _)| {
                    self.view.key(self.view.headings()[*index].0) | (1 << 63) == id.0
                }) {
                    self.focus_heading(index)
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SAMPLE;
    fn size(width: f32) -> Size {
        Size {
            width,
            height: 420.,
        }
    }
    #[test]
    fn presentation_controls_hit_testing_and_accessibility_during_reversal() {
        let mut reader = Reader::new(SAMPLE.into());
        let ms = Duration::from_millis;
        reader.resize(size(960.));
        reader.frame_at(ms(0), false);
        reader.watch_controls();
        reader.presentation.publish(reader.extractor.scene());
        let initial = reader.displayed(reader.toggle.0).unwrap();
        reader.toggle();
        reader.frame_at(ms(10), false);
        let id = reader
            .extractor
            .id(reader.toggle.0, VisualRole::Group)
            .unwrap();
        let target = reader.extractor.scene().visible_bounds(id).unwrap();
        assert_eq!(initial.y - target.y, 9.);
        let bottom = [initial.x + 1., initial.y + initial.size.height - 1.];
        assert!(reader.hit(reader.toggle.0, bottom));
        let (sample, _) = reader.extractor.scene().sample(ms(70)).unwrap();
        reader.presentation.publish(&sample);
        let shown = reader.displayed(reader.toggle.0).unwrap();
        assert!(target.y < shown.y && shown.y < initial.y);
        assert!(!reader.hit(reader.toggle.0, bottom));
        let tree = reader.tree(1.5);
        let (_, button) = tree.nodes.iter().find(|(id, _)| *id == NodeId(3)).unwrap();
        assert_eq!(button.bounds(), Some(Reader::screen(shown, 1.5)));
        reader.click([shown.x + 1., shown.y + 1.]);
        assert!(!reader.view.editing());
        reader.frame_at(ms(70), false);
        let (reverse, _) = reader.extractor.scene().sample(ms(70)).unwrap();
        assert_eq!(reverse.visible_bounds(id), Some(shown));
        assert!(reader.extractor.scene().sample(ms(130)).is_none());
        assert_eq!(reader.extractor.scene().visible_bounds(id), Some(initial));
    }

    #[test]
    fn reduced_motion_and_outline_recycling_stop_visual_tracks() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame_at(Duration::ZERO, false);
        reader.section(true);
        reader.frame_at(Duration::ZERO, false);
        assert!(
            reader
                .extractor
                .scene()
                .sample(Duration::from_millis(10))
                .is_some()
        );
        reader.resize(size(480.));
        reader.frame_at(Duration::from_millis(15), false);
        assert!(reader.extractor.scene().motions().next().is_none());
        reader.toggle();
        reader.frame_at(Duration::from_millis(20), false);
        assert!(
            reader
                .extractor
                .scene()
                .sample(Duration::from_millis(40))
                .is_some()
        );
        reader.frame_at(Duration::from_millis(40), true);
        assert!(
            reader
                .extractor
                .scene()
                .sample(Duration::from_millis(41))
                .is_none()
        );
        assert!(
            reader
                .frame_at(Duration::from_millis(50), false)
                .0
                .is_none()
        );
    }
    fn first(reader: &Reader) -> (u64, f32) {
        let item = reader
            .view
            .list()
            .semantics(|_| String::new())
            .items
            .remove(0);
        let row = reader.view.list().mounted(item.key).unwrap();
        (item.key, reader.ui.layout.geometry(row).unwrap().0.y)
    }
    #[test]
    fn color_skips_layout_and_type_preserves_anchor_and_matches_fresh_pixels() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        reader.section(true);
        reader.scroll(7.);
        reader.frame();
        let anchor = first(&reader);
        let before = reader.ui.layout.text_stats().unwrap();
        reader.switch_colors();
        let (transaction, stats) = reader.frame_stats();
        assert!(transaction.is_some());
        assert_eq!((stats.measured, stats.arranged), (0, 0));
        let after = reader.ui.layout.text_stats().unwrap();
        assert_eq!(
            (before.shapes, before.layouts),
            (after.shapes, after.layouts)
        );
        assert!(reader.frame().is_none());
        reader.switch_type();
        let (_, stats) = reader.frame_stats();
        assert!(stats.measured > 0);
        assert_eq!(first(&reader), anchor);
        let mut fresh = Reader::new(SAMPLE.into());
        fresh.switch_colors();
        fresh.switch_type();
        fresh.resize(size(960.));
        fresh.frame();
        fresh.scroll(reader.offset() as f32);
        fresh.frame();
        for scale in [1., 1.5] {
            let image = |reader: &Reader| {
                syna::render::cpu_frame_scaled(
                    reader.extractor.scene(),
                    (960. * scale) as u16,
                    (420. * scale) as u16,
                    scale,
                )
            };
            assert!(image(&reader).data_as_u8_slice() == image(&fresh).data_as_u8_slice());
        }
    }

    #[test]
    fn independent_view_scopes_survive_row_recycling() {
        let mut ui = Ui::default();
        ui.layout.set_text(fonts(), 1.);
        let root = ui.column();
        let mut left = MarkdownView::mount(&mut ui, root, "First paragraph\n\n".repeat(80));
        let mut right = MarkdownView::mount(&mut ui, root, "Second paragraph".into());
        ui.world.set(left.root(), Theme::TEXT, 123).unwrap();
        ui.world.set(left.root(), Theme::SCALE, 1.5).unwrap();
        for view in [&mut left, &mut right] {
            view.resize(&mut ui, size(400.));
            view.update(&mut ui).unwrap();
        }
        let key = left.key(0);
        let old = left.list().mounted(key).unwrap();
        left.scroll(2000.);
        left.update(&mut ui).unwrap();
        assert!(left.list().mounted(key).is_none());
        Colors::DARK.apply(&mut ui.world).unwrap();
        left.scroll(-2000.);
        for (view, color, font_size) in
            [(&mut left, 123, 25.5), (&mut right, Colors::DARK.text, 17.)]
        {
            view.update(&mut ui).unwrap();
            let row = view.list().mounted(view.key(0)).unwrap();
            let label = ui.world.children(row).next().unwrap();
            assert_eq!(
                ui.world.resolve(label, TextStyle::COLOR).unwrap().value,
                color
            );
            assert_eq!(
                ui.world.resolve(label, TextStyle::SIZE).unwrap().value,
                font_size
            );
        }
        assert_ne!(left.list().mounted(key), Some(old));
    }

    #[test]
    fn anchor_survives_reflow_and_prepend_and_matches_fresh_pixels() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        reader.section(true);
        reader.scroll(7.);
        reader.frame();
        let anchor = first(&reader);
        assert_eq!(anchor.1, -7.);
        reader.resize(size(360.));
        reader.frame();
        assert_eq!(first(&reader), anchor);
        assert!(reader.outline.is_empty());
        let next = format!("New introduction\n\n{SAMPLE}");
        reader.view.replace(&mut reader.ui, next.clone());
        reader.frame();
        assert_eq!(first(&reader), anchor);
        let mut fresh = Reader::new(next);
        fresh.resize(size(360.));
        fresh.scroll(reader.offset() as f32);
        fresh.frame();
        assert_eq!(reader.view.document(), fresh.view.document());
        let image = |reader: &Reader| syna::render::cpu_frame(reader.extractor.scene(), 360, 420);
        assert_eq!(
            image(&reader).data_as_u8_slice(),
            image(&fresh).data_as_u8_slice()
        );
    }
    #[test]
    fn outline_and_floating_control_share_pointer_and_accessible_targets() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        reader.click([48., 390.]);
        reader.click([120., 390.]);
        reader.frame();
        assert!(reader.dark && reader.large);
        reader.access(NodeId(4), Action::Click);
        reader.access(NodeId(5), Action::Click);
        reader.frame();
        assert!(!reader.dark && !reader.large);
        let tree = reader.tree(1.5);
        assert!(
            tree.nodes
                .iter()
                .any(|(_, node)| node.role() == Role::Heading && node.level() == Some(1))
        );
        let (id, _) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::Button && node.label() == Some("In the field"))
            .unwrap();
        reader.access(*id, Action::Click);
        reader.frame();
        assert_eq!(reader.offset(), reader.view.headings()[2].1);
        reader.click([930., 390.]);
        assert_eq!(reader.offset(), 0.);
        let rect = reader.ui.layout.geometry(reader.outline[1].1).unwrap().0;
        reader.click([rect.x + 1., rect.y + 1.]);
        assert_eq!(reader.offset(), reader.view.headings()[1].1);
        reader.access(NodeId(2), Action::Click);
        assert_eq!(reader.offset(), 0.);
    }
    #[test]
    fn long_tokens_wrap_in_paragraphs_and_fences() {
        let token = "abcdef012345".repeat(40);
        let mut reader = Reader::new(format!("{token}\n\n```\n{token}\n```"));
        reader.resize(size(340.));
        reader.frame();
        for index in 0..2 {
            let row = reader.view.list().mounted(reader.view.key(index)).unwrap();
            let rect = reader.ui.layout.geometry(row).unwrap().0;
            assert!(rect.size.height > 100.);
            reader.scroll(rect.size.height);
            reader.frame();
        }
    }
}

#[cfg(test)]
mod editing_tests {
    use super::*;
    fn setup(source: &str) -> Reader {
        let mut reader = Reader::new(source.into());
        reader.resize(Size {
            width: 580.,
            height: 320.,
        });
        reader.frame();
        reader
    }
    fn select(reader: &mut Reader, start: usize, end: usize) {
        assert!(reader.edit(Command::Custom(Edit::Select {
            anchor: Caret::at(start),
            focus: Caret::at(end)
        })));
    }
    #[test]
    fn grid_columns_align_wrap_and_recycle_as_one_block() {
        let table = crate::SAMPLE
            .split_once("| Target")
            .unwrap()
            .1
            .split_once("\n\n")
            .unwrap()
            .0;
        let mut reader = setup(&format!("| Target{table}\n\n{}", "More\n\n".repeat(40)));
        let key = reader.view.key(0);
        let grid = reader.view.list().mounted(key).unwrap();
        let geometry = |reader: &Reader| {
            reader
                .ui
                .world
                .children(grid)
                .map(|cell| reader.ui.layout.geometry(cell).unwrap().0)
                .collect::<Vec<_>>()
        };
        let wide = geometry(&reader);
        assert_eq!(wide.len(), 12);
        for row in wide.chunks(3) {
            for (cell, header) in row.iter().zip(&wide) {
                assert_eq!(cell.x, header.x);
                assert_eq!(cell.size.width, header.size.width);
            }
        }
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let table = tree
            .state()
            .focus()
            .unwrap()
            .filtered_children(&accesskit_consumer::common_filter)
            .find(|node| matches!(node.role(), Role::Table | Role::Grid))
            .unwrap();
        assert_eq!(table.data().column_count(), Some(3));
        assert_eq!(table.data().row_count(), Some(4));
        let rows: Vec<_> = table
            .filtered_children(&accesskit_consumer::common_filter)
            .collect();
        assert_eq!(rows.len(), 4);
        for (row_index, row) in rows.iter().enumerate() {
            assert_eq!(row.children().len(), 3);
            for (column_index, cell) in row.children().enumerate() {
                assert_eq!(cell.data().row_index(), Some(row_index));
                assert_eq!(cell.data().column_index(), Some(column_index));
            }
        }
        #[cfg(target_os = "macos")]
        {
            // Mirror both the adapter's AXRows selector guard and enumeration.
            // Checking filtered_children alone missed the empty native table.
            assert_eq!(table.role(), Role::Grid);
            assert!(table.is_container_with_selectable_children());
            let native_rows = table.items(accesskit_consumer::common_filter);
            assert!(
                native_rows
                    .map(|row| row.id())
                    .eq(rows.iter().map(|row| row.id()))
            );
            assert!(rows.iter().all(|row| row.role() == Role::TreeItem));
        }
        #[cfg(not(target_os = "macos"))]
        {
            assert_eq!(table.role(), Role::Table);
            assert!(rows.iter().all(|row| row.role() == Role::Row));
        }
        assert_eq!(
            rows[0].children().next().unwrap().role(),
            Role::ColumnHeader
        );
        let south = rows[2].children().nth(1).unwrap();
        assert_eq!(south.role(), Role::Cell);
        assert_eq!(south.value().as_deref(), Some("South"));
        assert_eq!(south.bounding_box().unwrap().x0, f64::from(wide[7].x));
        if let Some(path) = std::env::var_os("SYNA_TABLE_PREVIEW") {
            std::fs::write(
                path,
                syna::render::cpu_frame(reader.extractor.scene(), 580, 320)
                    .into_png()
                    .unwrap(),
            )
            .unwrap();
        }
        reader.resize(Size {
            width: 340.,
            height: 320.,
        });
        reader.frame();
        let narrow = geometry(&reader);
        assert!(narrow[6].size.height > wide[6].size.height);
        assert_eq!(narrow[7].size.height, narrow[6].size.height);
        reader.scroll(f32::MAX);
        reader.frame();
        assert!(!reader.ui.world.contains(grid));
        reader.scroll(-f32::MAX);
        reader.frame();
        let remounted = reader.view.list().mounted(key).unwrap();
        assert_eq!(reader.ui.world.children(remounted).count(), 12);
    }

    #[test]
    fn accessible_table_arrows_follow_readable_cell_children() {
        let mut reader = setup(
            "Before\n\n| Target | Direction | Instrument |\n|---|---|---|\n| Vega | Overhead | Naked eye |\n| Lagoon Nebula | South | Binoculars |\n\nAfter",
        );
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let document = tree.state().focus().unwrap();
        let table = document
            .filtered_children(&accesskit_consumer::common_filter)
            .nth(1)
            .unwrap();
        let first = table
            .filtered_children(&accesskit_consumer::common_filter)
            .next()
            .unwrap()
            .children()
            .next()
            .unwrap();
        let label = first
            .filtered_children(&accesskit_consumer::common_filter)
            .next()
            .unwrap();
        assert_eq!(label.role(), Role::Label);
        assert_eq!(label.value().as_deref(), Some("Target"));
        assert_eq!(
            document.document_range().text().matches("Target").count(),
            1
        );
        reader.request(table.id(), Action::Focus, None);
        reader.frame();
        let step = |reader: &mut Reader, direction, expected| {
            assert!(reader.step_table(direction));
            reader.frame();
            let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
            let focus = tree.state().focus().unwrap();
            assert_eq!(focus.role(), Role::Label);
            assert_eq!(focus.value().as_deref(), Some(expected));
            assert!(focus.bounding_box().is_some());
        };
        use Movement::{Down, Left, Right, Up};
        step(&mut reader, Right, "Target");
        reader.request(first.id(), Action::Focus, None);
        assert_eq!(reader.tree(1.).focus, label.id());
        for (direction, expected) in [
            (Right, "Direction"),
            (Down, "Overhead"),
            (Up, "Direction"),
            (Right, "Instrument"),
            (Right, "Vega"),
            (Left, "Instrument"),
            (Down, "Naked eye"),
            (Right, "Lagoon Nebula"),
            (Right, "South"),
            (Right, "Binoculars"),
            (Right, "After"),
        ] {
            step(&mut reader, direction, expected);
        }
        assert!(!reader.step_table(Right));
        reader.request(label.id(), Action::Focus, None);
        step(&mut reader, Left, "Before");
    }

    #[test]
    fn reading_cells_scrolls_tall_tables_and_ignores_stale_requests() {
        let source = format!(
            "| A | B |\n|---|---|\n{}",
            "| First | Second |\n".repeat(32)
        );
        let mut reader = setup(&source);
        reader.step_reading_focus(true);
        assert!(reader.step_table(Movement::Left));
        reader.frame();
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let last = tree.state().focus().unwrap();
        assert_eq!(last.value().as_deref(), Some("Second"));
        assert!(reader.offset() > 0.);
        assert!(last.bounding_box().unwrap().y1 <= f64::from(reader.size.height - FOOTER) + 0.1);
        reader.view.replace(&mut reader.ui, "Changed".into());
        reader.frame();
        reader.request(last.id(), Action::Focus, None);
        assert_eq!(reader.tree(1.).focus, DOCUMENT);
    }
    #[test]
    fn table_hit_testing_and_edits_preserve_cell_source() {
        let source = "| Name | Place |\n|:---|---:|\n| **Vega** | East |\n| Deneb | West |";
        let mut reader = setup(source);
        let grid = reader.view.list().mounted(reader.view.key(0)).unwrap();
        let cell = reader.ui.world.children(grid).nth(3).unwrap();
        let label = reader.ui.world.children(cell).next().unwrap();
        let rect = reader.ui.layout.geometry(label).unwrap().0;
        reader.drag([rect.x + 1., rect.y + 6.], false);
        let start = source.find("East").unwrap();
        assert_eq!(reader.view.selection().1.byte, start);
        reader.toggle();
        reader.frame();
        assert!((reader.view.caret().unwrap().x - rect.x).abs() < 2.);
        select(&mut reader, start, start + 4);
        reader.edit(Command::Custom(Edit::Insert("北".into())));
        reader.frame();
        assert_eq!(
            reader.view.source().to_string(),
            source.replace("East", "北")
        );
        reader.edit(Command::Undo);
        reader.toggle();
        reader.frame();
        assert_eq!(reader.view.source().to_string(), source);
    }
    #[test]
    fn table_navigation_copy_links_and_empty_cell_insertion() {
        let source = "| Star | Place |\n|:---|:---:|\n| [Vega](local) | East |\n| Deneb |  |";
        let mut reader = setup(source);
        reader.focus_link(false);
        assert_eq!(reader.view.destination(), Some("local"));
        let start = source.find("Vega").unwrap();
        let end = source.find("East").unwrap() + 4;
        select(&mut reader, start, end);
        reader.frame();
        let mut clipboard = Memory(String::new());
        assert!(
            reader
                .view
                .command(&mut reader.ui, Command::Copy, &mut clipboard)
        );
        assert_eq!(clipboard.0, "Vega\tEast");
        reader.toggle();
        select(&mut reader, end - 4, end - 4);
        reader.edit(Command::Custom(Edit::Move {
            direction: syna::edit::Movement::Down,
            extend: false,
        }));
        reader.frame();
        let caret = reader.view.selection().1.byte;
        assert!(
            source.rfind("  |").unwrap() <= caret && caret < source.len(),
            "{caret}"
        );
        reader.edit(Command::Custom(Edit::Insert("West".into())));
        reader.frame();
        reader.toggle();
        reader.frame();
        assert_eq!(
            reader.view.document().blocks[0].text,
            "Star\tPlace\nVega\tEast\nDeneb\tWest"
        );
    }
    #[test]
    fn theme_switches_preserve_composition_focus_selection_and_undo() {
        let mut reader = setup("First paragraph");
        reader.toggle();
        select(&mut reader, 0, 5);
        reader.edit(Command::Custom(Edit::Insert("Next".into())));
        select(&mut reader, 1, 3);
        reader.frame();
        let selection = reader.view.selection();
        reader.switch_colors();
        reader.frame();
        assert_eq!(reader.view.selection(), selection);
        reader
            .view
            .preedit(&mut reader.ui, "日本".into(), Some((3, 3)));
        reader.frame();
        for _ in 0..2 {
            reader.switch_type();
            reader.switch_colors();
            reader.frame();
            assert!(reader.view.composing());
            assert!(reader.view.caret().is_some());
            assert_eq!(reader.ui.input().focus(), Some(reader.view.root()));
            assert_eq!(reader.view.source().to_string(), "Next paragraph");
        }
        reader.view.preedit(&mut reader.ui, String::new(), None);
        reader.edit(Command::Undo);
        assert_eq!(reader.view.source().to_string(), "First paragraph");
    }

    #[test]
    fn edit_splits_merges_undoes_and_preserves_original_bytes() {
        let original = "# Title\r\n\r\nOne **two**.\r\n\r\nThree ✅";
        let mut reader = setup(original);
        reader.toggle();
        reader.frame();
        reader.toggle();
        assert_eq!(reader.view.source().to_string(), original);
        let start = original.find("two").unwrap();
        select(&mut reader, start, start);
        reader.toggle();
        reader.frame();
        assert_eq!(reader.view.document().blocks[1].text, "One **two**.");
        assert!(reader.view.caret().is_some());
        select(
            &mut reader,
            original.find("One").unwrap(),
            original.find("Three").unwrap(),
        );
        assert!(reader.edit(Command::Custom(Edit::Insert("Merged ".into()))));
        reader.frame();
        assert_eq!(
            reader.view.source().to_string(),
            "# Title\r\n\r\nMerged Three ✅"
        );
        for _ in 0..2 {
            reader.edit(Command::Custom(Edit::Newline));
        }
        reader.frame();
        assert_eq!(reader.view.document().blocks.len(), 3);
        for _ in 0..3 {
            assert!(reader.edit(Command::Undo));
        }
        assert_eq!(reader.view.source().to_string(), original);
        assert!(reader.edit(Command::Redo));
        reader.toggle();
        reader.frame();
        assert_eq!(
            *reader.view.document(),
            syna_markdown::Document::parse(reader.view.source().to_string())
        );
    }
    #[test]
    fn empty_document_composition_and_grapheme_history() {
        let mut reader = setup("");
        reader.toggle();
        reader.frame();
        assert!(reader.view.caret().is_some());
        reader
            .view
            .preedit(&mut reader.ui, "日本".into(), Some((3, 3)));
        reader.frame();
        assert_eq!(reader.view.source().len_bytes(), 0);
        reader.view.commit_ime(&mut reader.ui, "日本");
        reader.frame();
        assert_eq!(reader.view.source().to_string(), "日本");
        reader.edit(Command::Custom(Edit::Insert("👩‍💻".into())));
        reader.edit(Command::Custom(Edit::Backspace));
        assert_eq!(reader.view.source().to_string(), "日本");
        for _ in 0..3 {
            reader.edit(Command::Undo);
        }
        reader.frame();
        assert_eq!(reader.view.source().len_bytes(), 0);
    }
    #[test]
    fn destination_change_recycles_stale_link_and_tab_reaches_new_target() {
        let mut reader = setup("[one][id]\n\n[id]: https://first");
        assert!(reader.view.focus_link(&mut reader.ui, false));
        let tree = reader.tree(1.);
        let old = tree.focus;
        assert_eq!(reader.view.destination(), Some("https://first"));
        reader.toggle();
        let end = reader.view.source().len_bytes();
        select(&mut reader, end - 5, end);
        reader.edit(Command::Custom(Edit::Insert("second".into())));
        reader.toggle();
        reader.frame();
        reader.access(old, Action::Click);
        assert!(reader.external.is_none());
        assert!(reader.view.focus_link(&mut reader.ui, true));
        reader.activate();
        assert_eq!(reader.external.as_deref(), Some("https://second"));
    }
    #[test]
    fn styled_fonts_and_caret_survive_recycling_and_structural_edits() {
        let source = format!(
            "Plain **bold** *emphasis* `code`\n\n- first\n- second\n\n{}",
            "Paragraph.\n\n".repeat(45)
        );
        let mut reader = setup(&source);
        let row = reader.view.list().mounted(reader.view.key(0)).unwrap();
        let label = reader.ui.world.children(row).next().unwrap();
        let paragraph = reader
            .ui
            .layout
            .label(label)
            .unwrap()
            .paragraph
            .as_ref()
            .unwrap();
        let fonts: Vec<_> = paragraph
            .lines
            .iter()
            .flat_map(|line| line.runs.iter().map(|run| run.font))
            .collect();
        for font in [0, 1, 2, 4] {
            assert!(fonts.contains(&font), "missing font {font} in {fonts:?}");
        }
        reader.toggle();
        let start = source.find("- second").unwrap();
        select(&mut reader, start, start);
        reader.edit(Command::Custom(Edit::Insert("  ".into())));
        reader.frame();
        assert_eq!(
            reader.view.document().blocks[2].kind,
            Kind::Item { depth: 2 }
        );
        reader.scroll(2000.);
        reader.frame();
        assert!(!reader.ui.world.contains(row));
        reader.edit(Command::Undo);
        reader.frame();
        assert!(reader.view.caret().is_some());
        select(&mut reader, 0, 0);
        reader.edit(Command::Custom(Edit::Insert("```\n".into())));
        reader.frame();
        assert_eq!(reader.view.document().blocks[0].kind, Kind::Code);
        reader.toggle();
        reader.scroll(-f32::MAX);
        reader.frame();
        let mut fresh = setup(&reader.view.source().to_string());
        fresh.frame();
        assert_eq!(reader.view.document(), fresh.view.document());
        let image = |reader: &Reader| syna::render::cpu_frame(reader.extractor.scene(), 580, 320);
        assert!(image(&reader).data_as_u8_slice() == image(&fresh).data_as_u8_slice());
    }
    #[test]
    fn mac_filter_keeps_rendered_text_beyond_the_viewport() {
        use accesskit_consumer::common_filter;
        let mut reader = setup(&format!(
            "# Title\n\nRead **this**.\n\n{}Last",
            "Body\n\n".repeat(30)
        ));
        let tree = accesskit_consumer::Tree::new(reader.tree(2.), true);
        let document = tree.state().focus().unwrap();
        assert_eq!(document.role(), Role::Document);
        assert!(document.bounding_box().is_some());
        assert!(
            document
                .document_range()
                .text()
                .starts_with("Title\nRead this.\n")
        );
        let children: Vec<_> = document.filtered_children(&common_filter).collect();
        assert_eq!(children[0].role(), Role::Heading);
        let title = children[0]
            .filtered_children(&common_filter)
            .next()
            .unwrap();
        assert_eq!(title.value().as_deref(), Some("Title"));
        assert_eq!(children[1].role(), Role::Label);
        assert_eq!(children[1].value().as_deref(), Some("Read this."));
        assert_eq!(children[2].value().as_deref(), Some("Body"));
        for node in [title, children[1], children[2]] {
            assert!(node.supports_action(Action::Focus, &common_filter));
            reader.request(node.id(), Action::Focus, None);
            let focused = accesskit_consumer::Tree::new(reader.tree(2.), true);
            assert_eq!(focused.state().focus_id(), Some(node.id()));
        }
        reader.request(DOCUMENT, Action::Focus, None);
        let last = children.last().unwrap();
        assert_eq!(last.value().as_deref(), Some("Last"));
        assert!(last.bounding_box().is_none());
        reader.request(last.id(), Action::ScrollIntoView, None);
        reader.frame();
        let scrolled = accesskit_consumer::Tree::new(reader.tree(2.), true);
        assert!(
            scrolled
                .state()
                .node_by_id(last.id())
                .unwrap()
                .bounding_box()
                .is_some()
        );
        assert_eq!(
            scrolled.state().focus().unwrap().document_range().text(),
            document.document_range().text()
        );
    }

    #[test]
    fn reading_steps_visit_each_nonempty_block_once_in_both_directions() {
        let mut reader = setup(&format!(
            "# Title\n\n{}\n\n> Quote\n\n---\n\n## Next\n\n- One\n- Two\n- Three\n- Four\n",
            "A wrapped paragraph. ".repeat(24)
        ));
        let expected: Vec<_> = reader
            .view
            .document()
            .blocks
            .iter()
            .filter(|block| !block.text.trim().is_empty())
            .map(|block| block.text.clone())
            .collect();
        assert_eq!(expected.len(), 8);
        for (forward, text) in expected
            .iter()
            .map(|text| (true, text))
            .chain(expected.iter().rev().skip(1).map(|text| (false, text)))
        {
            reader.step_reading_focus(forward);
            reader.frame();
            let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
            let focus = tree.state().focus().unwrap();
            assert_eq!(focus.role(), Role::Label);
            assert_eq!(focus.value().as_ref(), Some(text));
            assert!(focus.bounding_box().is_some());
            reader.request(focus.id(), Action::ScrollIntoView, None);
            assert_eq!(reader.tree(1.).focus, focus.id());
        }
    }

    #[test]
    fn reading_focus_follows_paging_and_leaves_link_activation_behind() {
        let mut reader = setup(&format!(
            "[Link](https://example.org)\n\n{}",
            "More text\n\n".repeat(30)
        ));
        reader.focus_link(false);
        assert!(reader.view.destination().is_some());
        reader.request(DOCUMENT, Action::ScrollDown, None);
        reader.frame();
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let focus = tree.state().focus().unwrap();
        assert_eq!(focus.role(), Role::Label);
        assert_eq!(focus.value().as_deref(), Some("More text"));
        assert!(focus.bounding_box().is_some());
        reader.activate();
        assert!(reader.external.is_none());
        reader.focus_link(false);
        reader.activate();
        assert_eq!(reader.external.as_deref(), Some("https://example.org"));
    }

    #[test]
    fn editor_value_and_utf16_selection_round_trip_across_lines() {
        let source = format!("# Title\n\n{}a👩‍💻 **word**\n", "Body\n\n".repeat(30));
        let mut reader = setup(&source);
        reader.toggle();
        reader.frame();
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let editor = tree.state().focus().unwrap();
        assert_eq!(editor.role(), Role::MultilineTextInput);
        assert_eq!(editor.value().as_deref(), Some(source.as_str()));
        assert_eq!(editor.document_range().text(), source);
        assert_eq!(editor.line_range_from_index(1).unwrap().text(), "\n");
        assert!(
            editor
                .filtered_children(&accesskit_consumer::common_filter)
                .next()
                .is_none()
        );
        let position = |index| {
            editor
                .text_position_from_global_utf16_index(index)
                .unwrap()
                .to_degenerate_range()
                .to_text_selection()
                .focus
        };
        let start = source[..source.find('👩').unwrap()].encode_utf16().count();
        let selection = TextSelection {
            anchor: position(start),
            focus: position(start + "👩‍💻".encode_utf16().count()),
        };
        reader.request(
            editor.id(),
            Action::SetTextSelection,
            Some(ActionData::SetTextSelection(selection)),
        );
        reader.frame();
        let selected = accesskit_consumer::Tree::new(reader.tree(1.), true);
        assert_eq!(
            selected
                .state()
                .focus()
                .unwrap()
                .text_selection()
                .unwrap()
                .text(),
            "👩‍💻"
        );
        reader.request(
            editor.id(),
            Action::ReplaceSelectedText,
            Some(ActionData::Value("✅".into())),
        );
        reader.frame();
        let updated = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let field = updated.state().focus().unwrap();
        assert_eq!(field.value().unwrap(), source.replace("👩‍💻", "✅"));
        assert_eq!(
            field
                .text_selection_focus()
                .unwrap()
                .to_global_utf16_index(),
            start + 1
        );
    }

    #[test]
    fn empty_buffer_and_terminal_newline_have_a_caret_line() {
        for source in ["", "abc\n"] {
            let mut reader = setup(source);
            reader.toggle();
            select(&mut reader, source.len(), source.len());
            reader.frame();
            let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
            let editor = tree.state().focus().unwrap();
            assert_eq!(editor.value().as_deref(), Some(source));
            let caret = editor.text_selection_focus().unwrap();
            assert_eq!(caret.to_line_index(), source.matches('\n').count());
            assert_eq!(caret.to_global_utf16_index(), source.len());
        }
    }

    #[test]
    fn accessible_selection_and_view_copy_respect_cluster_boundaries() {
        let mut reader = setup("a👩‍💻 **word**\n\nNext");
        let run = NodeId(RUN | reader.view.key(0));
        let position = |character_index| TextPosition {
            node: run,
            character_index,
        };
        reader.request(
            NodeId(1),
            Action::SetTextSelection,
            Some(ActionData::SetTextSelection(TextSelection {
                anchor: position(1),
                focus: position(2),
            })),
        );
        let mut clipboard = Memory(String::new());
        assert!(
            reader
                .view
                .command(&mut reader.ui, Command::Copy, &mut clipboard)
        );
        assert_eq!(clipboard.0, "👩‍💻");
        reader.toggle();
        reader.edit(Command::Custom(Edit::Insert("λ".into())));
        reader.frame();
        assert_eq!(reader.view.source().to_string(), "aλ **word**\n\nNext");
    }
    #[test]
    fn editing_enter_splits_a_visual_line_and_clipboard_failure_is_atomic() {
        struct Unavailable;
        impl Clipboard for Unavailable {
            fn read(&mut self) -> Option<String> {
                None
            }
            fn write(&mut self, _: &str) -> bool {
                false
            }
        }
        let mut reader = setup("one two");
        reader.toggle();
        select(&mut reader, 3, 3);
        reader.edit(Command::Custom(Edit::Newline));
        reader.frame();
        assert_eq!(reader.view.document().blocks[0].text, "one\n two");
        reader.edit(Command::SelectAll);
        for command in [Command::Cut, Command::Paste] {
            assert!(
                !reader
                    .view
                    .command(&mut reader.ui, command, &mut Unavailable)
            );
            assert_eq!(reader.view.source().to_string(), "one\n two");
        }
        let mut clipboard = Memory("α\n\nβ".into());
        assert!(
            reader
                .view
                .command(&mut reader.ui, Command::Paste, &mut clipboard)
        );
        assert_eq!(reader.view.document().blocks.len(), 2);
        reader.edit(Command::Undo);
        reader.toggle();
        assert_eq!(reader.view.document().blocks[0].text, "one two");
    }
    struct Memory(String);
    impl Clipboard for Memory {
        fn read(&mut self) -> Option<String> {
            Some(self.0.clone())
        }
        fn write(&mut self, text: &str) -> bool {
            self.0 = text.into();
            true
        }
    }
    #[test]
    fn two_views_route_focus_copy_rendered_text_and_release_bindings() {
        let mut ui = Ui::default();
        ui.layout.set_text(fonts(), 1.);
        let root = ui.row();
        let mut first = MarkdownView::mount(&mut ui, root, "**First**\n\n[Second](url)".into());
        let mut other = MarkdownView::mount(&mut ui, root, "Other".into());
        let size = Size {
            width: 300.,
            height: 300.,
        };
        let rect = Rect {
            size: Size {
                width: 600.,
                ..size
            },
            ..Default::default()
        };
        for view in [&mut first, &mut other] {
            view.resize(&mut ui, size);
            view.update(&mut ui).unwrap();
        }
        ui.update(rect, Duration::ZERO).unwrap();
        let mut clipboard = Memory(String::new());
        assert!(first.focus(&mut ui));
        assert!(!other.command(&mut ui, Command::SelectAll, &mut clipboard));
        assert!(first.command(&mut ui, Command::SelectAll, &mut clipboard));
        assert!(first.command(&mut ui, Command::Copy, &mut clipboard));
        assert_eq!(clipboard.0, "First\nSecond");
        let signal = ui.world.signal(0x121212ff);
        ui.world
            .bind(first.root(), TextStyle::COLOR, move |context| {
                context.read(signal)
            })
            .unwrap();
        ui.update(rect, Duration::ZERO).unwrap();
        let old = first.root();
        #[cfg(feature = "inspect")]
        let previous = syna::inspect::Graph::capture(&ui.world);
        first.unmount(&mut ui);
        #[cfg(feature = "inspect")]
        {
            assert_eq!(previous.stale(&ui.world).len(), 1);
            assert!(
                syna::inspect::Graph::capture(&ui.world)
                    .stale(&ui.world)
                    .is_empty()
            );
        }
        ui.update(rect, Duration::ZERO).unwrap();
        assert!(!ui.world.contains(old));
        assert_eq!(ui.world.binding_stats().edges, 0);
        assert_ne!(ui.input().focus(), Some(old));
        assert!(other.focus(&mut ui));
    }
}
