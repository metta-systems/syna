mod find;
#[cfg(feature = "headless")]
mod headless;
mod navigation;
#[cfg(test)]
use accesskit::{Action, ActionData, NodeId, Role, TextPosition, TextSelection, TreeUpdate};
use alloc::sync::Arc;
use core::time::Duration;
#[cfg(any(test, feature = "inspect"))]
use syna::edit::Edit;
#[cfg(test)]
use syna::edit::Movement;
use syna::edit::{Caret, Clipboard, Operation};
use syna::{
    a11y::Request,
    accesskit::{Bridge, Update},
};
use syna::{animation::Timing, extract::VisualRole, render::Presentation};
use syna::{extract::Extractor, prelude::*, scene::Transaction, text::Text};
#[cfg(test)]
use syna_markdown::Kind;
use syna_markdown_view::MarkdownView;

const FOOTER: f32 = 64.;
const STATUS_HEIGHT: f32 = 46.;
const COMPACT_WIDTH: f32 = 560.;

fn footer_height(width: f32) -> f32 {
    if width < COMPACT_WIDTH {
        FOOTER + STATUS_HEIGHT
    } else {
        FOOTER
    }
}

fn word_count_message(count: usize) -> syna::l10n::Message {
    // TRANSLATORS: Number of words in the committed Markdown source.
    tr!("{count} words")
}

fn editor_message(gender: &str) -> syna::l10n::Message {
    // TRANSLATORS: The demo editor's gender is male or female. Use it if the verb requires agreement.
    tr!("Last edited by {author}", author = "Alex", gender)
}

pub(crate) fn fonts() -> Text {
    let data: [Arc<[u8]>; 7] = [
        dejavu::sans::regular().into(),
        dejavu::sans::bold().into(),
        dejavu::sans::oblique().into(),
        dejavu::sans::bold_oblique().into(),
        epaint_default_fonts::HACK_REGULAR.into(),
        epaint_default_fonts::NOTO_EMOJI_REGULAR.into(),
        include_bytes!("../fonts/NotoSansTamil.ttf")
            .as_slice()
            .into(),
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
    let tracks = [Track::Fixed(side), Track::Fraction(1.)];
    Grid::new(tracks, [Track::Fraction(1.)])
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
const LANGUAGES: [(&str, &str); 5] = [
    ("en", include_str!("../locales/en.ftl")),
    ("es", include_str!("../locales/es.ftl")),
    ("ta", include_str!("../locales/ta.ftl")),
    ("ar", include_str!("../locales/ar.ftl")),
    ("he", include_str!("../locales/he.ftl")),
];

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
    status: Container,
    controls: Container,
    find: Option<find::Find>,
    status_labels: Option<(LabelHandle, LabelHandle)>,
    gender: String,
    last_count: usize,
    language: usize,
    catalogs: [Option<Arc<syna::l10n::Catalog>>; LANGUAGES.len()],
    caption_editing: bool,
    clipboard: Box<dyn Clipboard>,
    pub external: Option<String>,
    pub extractor: Extractor,
    size: Size,
    side: f32,
    outline_cursor: Option<u64>,
    outline: Vec<(usize, Entity)>,
    outline_range: core::ops::Range<usize>,
    pub bridge: Bridge,
}
impl Reader {
    pub fn new(source: String) -> Self {
        static GENDER: std::sync::LazyLock<&str> =
            std::sync::LazyLock::new(|| if fastrand::bool() { "female" } else { "male" });
        Self::with_gender(source, &GENDER)
    }
    fn with_gender(source: String, gender: &str) -> Self {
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
        // Switching the reader chrome must preserve document coordinates.
        ui.world
            .set(view.root(), LayoutStyle::DIRECTION, Direction::Ltr)
            .unwrap();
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
                ui.world
                    .insert(part.0, syna::input::Interactive::default())
                    .unwrap();
                let caption = label(&mut ui, part, text, size, Colors::LIGHT.surface);
                (part, caption)
            };
        let (theme_button, theme_caption) = control("Theme", Some(14.), None, 82., 15.);
        let (type_button, _) = control("Aa", Some(102.), None, 48., 16.);
        let (toggle, caption) = control("Edit", None, Some(60.), 76., 15.);
        let (button, _) = control("↑", None, Some(14.), 40., 22.);
        let status = controls.child(
            &mut ui,
            Flex {
                align: Align::Center,
                justify: Justify::Center,
                gap: 2.,
                ..Default::default()
            },
        );
        let last_count = view.word_count();
        let words = status.localized_label(&mut ui, word_count_message(last_count));
        let credit = status.localized_label(&mut ui, editor_message(gender));
        ui.world.set_style(status.0, TextStyle::SIZE, 13.).unwrap();
        ui.world
            .bind(status.0, TextStyle::COLOR, move |context| {
                context.property(root.0, Theme::TEXT)
            })
            .unwrap();
        ui.bind_message(LabelHandle(theme_caption), tr!("Theme"));
        ui.bind_message(LabelHandle(caption), tr!("Edit"));
        animate(&mut ui, toggle.0);
        let mut reader = Self {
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
            status,
            controls,
            find: None,
            status_labels: Some((words, credit)),
            gender: gender.to_owned(),
            last_count,
            language: 0,
            catalogs: Default::default(),
            caption_editing: false,
            view,
            clipboard: Box::new(SystemClipboard(None)),
            external: None,
            extractor: Extractor::default(),
            size: Size::default(),
            side: 0.,
            outline_cursor: None,
            outline: vec![],
            outline_range: 0..0,
            bridge: Bridge::default(),
        };
        reader.set_language(0);
        reader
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
    fn rtl(&self) -> bool {
        self.catalogs[self.language]
            .as_ref()
            .is_some_and(|catalog| catalog.is_rtl())
    }

    pub fn window_title(&self) -> String {
        let title = if self.view.editing() {
            tr!("Editing in memory  ·  Esc to view")
        } else {
            tr!("Reading room  ·  F2 to edit")
        };
        format!(
            "Syna  /  {}",
            self.ui
                .translate(self.root.0, &title)
                .expect("reader title")
        )
    }

    pub fn switch_language(&mut self) -> &'static str {
        self.set_language((self.language + 1) % LANGUAGES.len())
    }
    fn set_language(&mut self, language: usize) -> &'static str {
        self.language = language;
        let (locale, resource) = LANGUAGES[self.language];
        let catalog = self.catalogs[self.language].get_or_insert_with(|| {
            Arc::new(
                syna::l10n::Catalog::new(locale, resource, include!("../locales/keys.rs"))
                    .expect("validated reader catalog"),
            )
        });
        self.ui
            .world
            .set(
                self.root.0,
                Localization::CATALOG,
                Some(Arc::clone(catalog)),
            )
            .unwrap();
        let direction = if self.rtl() {
            Direction::Rtl
        } else {
            Direction::Ltr
        };
        self.ui
            .world
            .set(self.root.0, LayoutStyle::DIRECTION, direction)
            .unwrap();
        locale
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
            let (background, foreground) = if self.ui.input().focus() == Some(part.0) {
                (colors.focus, Colors::LIGHT.text)
            } else {
                (background, foreground)
            };
            fill(&mut self.ui, part.0, background);
            let label = self.ui.world.children(part.0).next().unwrap();
            self.ui
                .world
                .set_style(label, TextStyle::COLOR, foreground)
                .unwrap();
        }
    }
    pub fn edit(&mut self, operation: Operation) -> bool {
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
            .command(&mut self.ui, operation, self.clipboard.as_mut())
    }
    pub fn toggle(&mut self) {
        if !self.view.editing()
            && self.view.selection() == (Caret::default(), Caret::default())
            && self.offset() > 0.
        {
            self.view.point(&mut self.ui, [0., 0.], false);
        }
        self.view.set_editing(&mut self.ui, !self.view.editing());
    }
    pub fn activate(&mut self) {
        if self.find_focused() || self.view.reading_focused() {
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
    fn document_left(&self) -> f32 {
        if self.rtl() { 0. } else { self.side }
    }
    pub fn drag(&mut self, point: [f32; 2], extend: bool) {
        if extend
            && let Some(find) = &mut self.find
            && find.field.focused(&self.ui)
        {
            find.field
                .point(&mut self.ui, point, true, self.clipboard.as_mut());
            return;
        }
        if extend && point[1] < 0. {
            self.scroll(-20.);
        }
        if extend && point[1] > self.size.height - footer_height(self.size.width) {
            self.scroll(20.);
        }
        let local = [
            (point[0] - self.document_left()).clamp(0., (self.size.width - self.side - 1.).max(0.)),
            point[1].clamp(
                0.,
                (self.size.height - footer_height(self.size.width) - 1.).max(0.),
            ),
        ];
        self.view.point(&mut self.ui, local, extend);
    }
    #[cfg(test)]
    pub fn focus_link(&mut self, reverse: bool) {
        self.view.focus(&mut self.ui);
        self.view.focus_link(&mut self.ui, reverse);
    }
    fn focus_heading(&mut self, index: usize) {
        self.view.focus(&mut self.ui);
        self.view.focus_heading(index);
    }
    pub fn focus_visible_text(&mut self) {
        self.view.focus_visible_text();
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
            let compact = size.width < COMPACT_WIDTH;
            let inset = if compact { 14. } else { 154. };
            self.ui
                .world
                .set(
                    self.status.0,
                    Attached::<AbsolutePlacement>::VALUE,
                    AbsolutePlacement {
                        left: Some(inset),
                        right: Some(inset),
                        bottom: Some(if compact { FOOTER } else { 10. }),
                        height: Some(STATUS_HEIGHT),
                        ..Default::default()
                    },
                )
                .unwrap();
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
                height: (size.height - footer_height(size.width)).max(1.),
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
        let available = count > 0 && !self.view.headings().is_empty();
        if available
            != self
                .ui
                .world
                .get::<syna::input::Interactive>(self.sidebar.0)
                .is_some()
        {
            if available {
                self.ui
                    .world
                    .insert(self.sidebar.0, syna::input::Interactive::default())
                    .unwrap();
            } else {
                if self.outline_focused() {
                    self.view.focus(&mut self.ui);
                }
                self.ui
                    .world
                    .remove::<syna::input::Interactive>(self.sidebar.0);
            }
        }
        let cursor = if self.outline_focused() && available {
            let index = self.outline_index().unwrap_or(active);
            self.outline_cursor = Some(self.view.key(self.view.headings()[index].0));
            Some(index)
        } else {
            self.outline_cursor = None;
            None
        };
        let start = cursor
            .unwrap_or(active)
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
            fill(
                &mut self.ui,
                entity,
                if cursor == Some(index) {
                    colors.focus
                } else {
                    0
                },
            );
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
                    if cursor == Some(index) {
                        Colors::LIGHT.text
                    } else if index == active {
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
        if let Some(find) = &mut self.find
            && find
                .field
                .point(&mut self.ui, point, false, self.clipboard.as_mut())
        {
            return true;
        }
        let target = [self.theme_button, self.type_button, self.button]
            .into_iter()
            .find(|part| self.ui.input().contains_point(part.0, point))
            .map(|part| part.0)
            .or_else(|| self.hit(self.toggle.0, point).then_some(self.toggle.0))
            .or_else(|| {
                self.outline
                    .iter()
                    .find(|(_, entity)| self.hit(*entity, point))
                    .map(|&(_, entity)| entity)
            });
        if let Some(owner) = target {
            self.activate_control(owner);
        } else if (self.document_left()..self.document_left() + self.size.width - self.side)
            .contains(&point[0])
            && point[1] < self.size.height - footer_height(self.size.width)
        {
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
        self.layout_find(colors);
        self.update_outline(colors);
        let count = self.view.word_count();
        if self.last_count != count {
            self.last_count = count;
            if let Some((words, _)) = self.status_labels {
                self.ui.bind_message(words, word_count_message(count));
            }
        }
        if self.caption_editing != self.view.editing() {
            self.caption_editing = self.view.editing();
            self.ui.bind_message(
                LabelHandle(self.caption),
                if self.caption_editing {
                    tr!("View")
                } else {
                    tr!("Edit")
                },
            );
        }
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
        if self.extractor.scene().epoch == 0 {
            self.view.focus(&mut self.ui);
        }
        self.focus_new_find();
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
    fn providers(
        &self,
        window: &syna::a11y::Window,
    ) -> (String, impl Iterator<Item = syna::a11y::Subtree> + use<>) {
        let localized = |message: syna::l10n::Message| {
            self.ui
                .translate(self.root.0, &message)
                .expect("reader translation")
        };
        let controls = [
            self.ui.accessible_button(
                self.theme_button.0,
                if self.dark {
                    localized(tr!("Use light theme"))
                } else {
                    localized(tr!("Use dark theme"))
                },
                None,
            ),
            self.ui.accessible_button(
                self.type_button.0,
                if self.large {
                    localized(tr!("Use normal text"))
                } else {
                    localized(tr!("Use larger text"))
                },
                None,
            ),
            self.ui
                .accessible_button(self.button.0, localized(tr!("Back to top")), None),
            self.ui.accessible_button(
                self.toggle.0,
                if self.view.editing() {
                    localized(tr!("View document"))
                } else {
                    localized(tr!("Edit document"))
                },
                self.displayed(self.toggle.0),
            ),
            self.view.accessibility_update(&self.ui, window),
        ];
        let cursor = self.outline_index();
        let outline = self
            .outline
            .iter()
            .map(|&(index, entity)| {
                let title = &self.view.document().blocks[self.view.headings()[index].0].text;
                let mut tree = self
                    .ui
                    .accessible_button(entity, title, self.displayed(entity));
                if cursor == Some(index) {
                    tree.focus = Some(tree.root);
                }
                tree
            })
            .collect::<Vec<_>>();
        (
            localized(tr!("Reading room")),
            controls.into_iter().chain(outline).chain(
                self.find
                    .as_ref()
                    .and_then(|find| find.field.accessibility(&self.ui)),
            ),
        )
    }
    pub fn accessibility(&mut self, scale: f64) -> Update {
        let (title, providers) = self.providers(&self.bridge.window);
        self.ui
            .accessibility(&mut self.bridge.window, &title, providers);
        self.bridge.update(scale)
    }

    pub fn control_update(&mut self) -> Update {
        let changes = core::iter::once(self.toggle.0)
            .chain(self.outline.iter().map(|&(_, entity)| entity))
            .map(|entity| (entity, self.displayed(entity).unwrap_or_default()))
            .collect::<Vec<_>>();
        self.bridge.geometry(changes)
    }

    pub fn dispatch_access(&mut self, request: Request) {
        let owner = request.owner;
        if let Some(find) = &mut self.find
            && owner == find.field.root()
        {
            find.field
                .accessible_request(&mut self.ui, request, self.clipboard.as_mut());
            return;
        }
        if owner == self.view.root() {
            if self
                .view
                .accessible_request(&mut self.ui, request, self.clipboard.as_mut())
                .is_some()
            {
                self.activate();
            }
        } else if request.action == syna::a11y::Action::Click {
            self.activate_control(owner);
        } else if request.action == syna::a11y::Action::Focus {
            self.ui
                .change_focus(|input, world| input.focus_entity(world, owner));
        }
    }

    #[cfg(test)]
    fn tree(&mut self, scale: f64) -> TreeUpdate {
        self.accessibility(scale);
        self.bridge.snapshot()
    }
    #[cfg(test)]
    fn request(&mut self, id: NodeId, action: Action, data: Option<ActionData>) {
        if let Some(request) = self.bridge.request(&self.ui.world, id, action, data) {
            self.dispatch_access(request);
        }
    }
    #[cfg(test)]
    fn access(&mut self, id: NodeId, action: Action) {
        self.request(id, action, None)
    }
    #[cfg(test)]
    fn control(&mut self, name: &str) {
        let id = self
            .tree(1.)
            .nodes
            .into_iter()
            .find(|(_, node)| node.label() == Some(name))
            .unwrap()
            .0;
        self.access(id, Action::Click);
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
    fn status_catalogs(
        locale: &str,
        entries: &[(&str, &str)],
        bytes: &[u8],
    ) -> [Arc<syna::l10n::Catalog>; 3] {
        use syna::l10n::{Catalog, Table};
        let keys = include!("../locales/keys.rs");
        let (_, ftl) = LANGUAGES
            .iter()
            .find(|(language, _)| *language == locale)
            .unwrap();
        [
            Catalog::new(locale, ftl, keys).unwrap().into(),
            Catalog::from_table(locale, Table { keys, entries })
                .unwrap()
                .into(),
            Catalog::from_mo(locale, bytes, keys).unwrap().into(),
        ]
    }

    fn assert_status(reader: &mut Reader, expected: &str) {
        reader.frame();
        let visible = reader
            .ui
            .world
            .children(reader.status.0)
            .find(|&entity| reader.ui.semantics(entity).unwrap().name == expected)
            .unwrap_or_else(|| {
                panic!(
                    "missing {expected:?} in {:?}",
                    reader
                        .ui
                        .world
                        .children(reader.status.0)
                        .map(|entity| reader.ui.semantics(entity).unwrap().name.clone())
                        .collect::<Vec<_>>()
                )
            });
        let label = reader.ui.layout.label(visible).unwrap();
        assert_eq!(label.paragraph.as_ref().unwrap().missing, 0);
        assert!(label.bounds.size.width > 0. && label.bounds.size.height > 0.);
        let tree = reader.tree(1.);
        assert_eq!(
            tree.nodes
                .iter()
                .filter(|(_, node)| node.value() == Some(expected))
                .count(),
            1,
            "{expected:?}"
        );
    }

    #[test]
    fn arabic_catalog_alone_selects_six_word_forms_in_the_footer() {
        for catalog in status_catalogs(
            "ar",
            include!("../tests/catalogs/ar.rs"),
            include_bytes!("../tests/catalogs/ar.mo"),
        ) {
            let mut reader = Reader::new(String::new());
            reader.resize(size(340.));
            reader.catalogs[3] = Some(catalog);
            reader.set_language(3);
            for (count, expected) in [
                (0, "لا توجد كلمات"),
                (1, "كلمة واحدة"),
                (2, "كلمتان"),
                (3, "\u{2068}3\u{2069} كلمات"),
                (11, "\u{2068}11\u{2069} كلمةً"),
                (100, "\u{2068}100\u{2069} كلمة"),
            ] {
                reader.view.replace(&mut reader.ui, "كلمة ".repeat(count));
                assert_status(&mut reader, expected);
            }
        }
    }

    #[test]
    fn hebrew_verb_agrees_with_the_same_author_in_each_catalog() {
        for catalog in status_catalogs(
            "he",
            include!("../tests/catalogs/he.rs"),
            include_bytes!("../tests/catalogs/he.mo"),
        ) {
            for (gender, wording) in [("female", "ערכה לאחרונה"), ("male", "ערך לאחרונה")]
            {
                let mut reader = Reader::with_gender("One".into(), gender);
                reader.resize(size(960.));
                reader.catalogs[4] = Some(catalog.clone());
                assert_status(&mut reader, "Last edited by \u{2068}Alex\u{2069}");
                reader.set_language(4);
                assert_status(&mut reader, &format!("\u{2068}Alex\u{2069} {wording}"));
                reader.switch_language();
                assert_status(&mut reader, "\u{2068}1\u{2069} word");
            }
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
        let (_, button) = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("View document"))
            .unwrap();
        assert_eq!(button.bounds(), Some(syna::accesskit::screen(shown, 1.5)));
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
    fn switched_rtl_reader_matches_a_fresh_layout_at_both_scales() {
        let mut reader = Reader::new(SAMPLE.into());
        reader.resize(size(960.));
        reader.frame();
        let mut fresh = Reader::new(SAMPLE.into());
        for _ in 0..3 {
            reader.switch_language();
            reader.frame();
            fresh.switch_language();
        }
        fresh.resize(size(960.));
        fresh.frame();
        assert!(reader.frame().is_none());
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
        reader.control("Use light theme");
        reader.control("Use normal text");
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
        reader.control("Back to top");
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
        for language in [0, 3, 4] {
            check_table_navigation(language);
        }
    }

    fn check_table_navigation(language: usize) {
        let mut reader = setup(
            "Before\n\n| Target | Direction | Instrument |\n|---|---|---|\n| Vega | Overhead | Naked eye |\n| Lagoon Nebula | South | Binoculars |\n\nAfter",
        );
        reader.set_language(language);
        reader.frame();
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let document = tree.state().focus().unwrap();
        let reading_order = document.document_range().text();
        assert!(reading_order.find("Before").unwrap() < reading_order.find("Target").unwrap());
        assert!(reading_order.find("Binoculars").unwrap() < reading_order.find("After").unwrap());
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
            assert!(reader.view.navigate_reading(&reader.ui, direction));
            reader.frame();
            let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
            let focus = tree.state().focus().unwrap();
            assert_eq!(focus.role(), Role::Label);
            assert_eq!(focus.value().as_deref(), Some(expected));
            assert!(focus.bounding_box().is_some());
        };
        reader
            .ui
            .set_screen_reader_override(Some(ScreenReader::Active));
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
        assert!(!reader.view.navigate_reading(&reader.ui, Right));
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
        reader.view.step_reading_focus(true);
        assert!(reader.view.step_table(&reader.ui, Movement::Left));
        reader.frame();
        let tree = accesskit_consumer::Tree::new(reader.tree(1.), true);
        let last = tree.state().focus().unwrap();
        assert_eq!(last.value().as_deref(), Some("Second"));
        assert!(reader.offset() > 0.);
        assert!(
            last.bounding_box().unwrap().y1
                <= f64::from(reader.size.height - footer_height(reader.size.width)) + 0.1
        );
        reader.view.replace(&mut reader.ui, "Changed".into());
        reader.frame();
        reader.request(last.id(), Action::Focus, None);
        let current = reader.tree(1.);
        assert!(
            current
                .nodes
                .iter()
                .any(|(id, node)| *id == current.focus && node.role() == Role::Document)
        );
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
    fn mirrored_reader_preserves_link_hits_and_visual_caret_motion() {
        let source = "[Guide](https://example.org) שלום 123";
        let mut reader = setup(source);
        reader.resize(Size {
            width: 960.,
            height: 420.,
        });
        reader.frame();
        for _ in 0..5 {
            reader.switch_language();
            reader.frame();
            let row = reader.view.list().mounted(reader.view.key(0)).unwrap();
            let label = reader.ui.world.children(row).next().unwrap();
            let bounds = reader.ui.layout.geometry(label).unwrap().0;
            assert!(reader.click([bounds.x + 9., bounds.y + 6.]));
            assert_eq!(reader.view.destination(), Some("https://example.org"));
        }
        for language in [3, 4] {
            reader.set_language(language);
            reader.frame();
            assert!(reader.rtl());
            reader.toggle();
            reader.frame();
            let byte = source.find('ו').unwrap();
            select(&mut reader, byte, byte);
            reader.edit(Command::Custom(Edit::Move {
                direction: Movement::Right,
                extend: false,
            }));
            assert_eq!(reader.view.selection().1.byte, source.find('ל').unwrap());
            reader.edit(Command::Custom(Edit::Move {
                direction: Movement::Left,
                extend: false,
            }));
            assert_eq!(reader.view.selection().1.byte, byte);
            assert_eq!(reader.view.source().to_string(), source);
            reader.toggle();
            reader.frame();
        }
    }

    #[test]
    fn tamil_caret_skips_vowel_sign_and_undo_restores_the_cluster() {
        let mut reader = setup("கி அ");
        reader.set_language(2);
        reader.toggle();
        reader.frame();
        select(&mut reader, 0, 0);
        reader.edit(Command::Custom(Edit::Move {
            direction: Movement::Right,
            extend: false,
        }));
        assert_eq!(reader.view.selection().1.byte, "கி".len());
        reader.edit(Command::Custom(Edit::Backspace));
        assert_eq!(reader.view.source().to_string(), " அ");
        reader.edit(Command::Undo);
        assert_eq!(reader.view.source().to_string(), "கி அ");
    }

    #[test]
    fn switching_locale_refreshes_offscreen_empty_cells_and_window_name() {
        let mut reader = setup(&format!(
            "{}| A | B |\n|---|---|\n|  | x |",
            "Paragraph\n\n".repeat(40)
        ));
        let tree = reader.tree(1.);
        let blank = tree
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Blank"))
            .unwrap()
            .0;
        reader.switch_language();
        reader.frame();
        let tree = reader.tree(1.);
        assert!(
            tree.nodes
                .iter()
                .any(|(id, node)| *id == blank && node.label() == Some("En blanco"))
        );
        assert!(tree.nodes.iter().any(
            |(_, node)| node.role() == Role::Window && node.label() == Some("Sala de lectura")
        ));
    }

    #[test]
    fn translated_controls_fit_minimum_width() {
        let mut reader = setup("one two three");
        reader.resize(Size {
            width: 340.,
            height: 300.,
        });
        for language in 0..LANGUAGES.len() {
            reader.set_language(language);
            assert_eq!(
                reader.window_title().contains("Reading room"),
                language == 0
            );
            assert_controls_fit(&mut reader);
        }
        // Exercise expansion beyond the shipped translations.
        reader.catalogs[1] = Some(Arc::new(
            syna::l10n::Catalog::new("es", "edit = Editar texto", &[("Edit", None, "edit")])
                .unwrap(),
        ));
        reader.set_language(1);
        assert_controls_fit(&mut reader);
        assert_eq!(
            reader.ui.semantics(reader.caption).unwrap().name,
            "Editar texto"
        );
    }

    fn assert_controls_fit(reader: &mut Reader) {
        reader.frame();
        let title = reader.window_title();

        for parent in [reader.status, reader.theme_button, reader.toggle] {
            let area = reader.ui.layout.geometry(parent.0).unwrap().0;
            for child in reader.ui.world.children(parent.0) {
                let label = reader.ui.layout.label(child).unwrap();
                let paragraph = label.paragraph.as_ref().unwrap();
                assert_eq!(paragraph.missing, 0);
                assert!(
                    label.bounds.x >= area.x - 0.1
                        && label.bounds.x + paragraph.size.width <= area.x + area.size.width + 0.1
                        && paragraph.size.height <= area.size.height + 0.1,
                    "{title} {:?} {:?} {:?}",
                    area,
                    label.bounds,
                    paragraph.size
                );
            }
        }
    }

    #[test]
    fn word_count_tracks_committed_edits_and_restores_with_undo() {
        let mut reader = setup("one\ntwo שלוש");
        reader.toggle();
        select(&mut reader, 3, 4);
        reader.edit(Command::Custom(Edit::Backspace));
        reader.frame();
        assert_eq!(reader.view.word_count(), 2);
        reader
            .view
            .preedit(&mut reader.ui, " one two ".into(), None);
        reader.frame();
        assert_eq!(reader.view.word_count(), 2);
        reader.view.commit_ime(&mut reader.ui, " தமிழ் ");
        reader.frame();
        assert_eq!(reader.view.word_count(), 4);
        reader.edit(Command::Undo);
        reader.frame();
        assert_eq!(reader.view.word_count(), 2);
        reader.edit(Command::Undo);
        reader.frame();
        assert_eq!(reader.view.word_count(), 3);
        assert_eq!(
            reader
                .ui
                .semantics(reader.status_labels.unwrap().0.0)
                .unwrap()
                .name,
            "\u{2068}3\u{2069} words"
        );
    }

    #[test]
    fn locale_switches_preserve_the_editor_and_update_accessibility() {
        let mut reader = setup("First paragraph");
        reader.resize(Size {
            width: 960.,
            height: 420.,
        });
        reader.toggle();
        select(&mut reader, 0, 5);
        reader.edit(Command::Custom(Edit::Insert("Next".into())));
        select(&mut reader, 1, 3);
        reader.frame();
        let selection = reader.view.selection();
        reader
            .view
            .preedit(&mut reader.ui, "日本".into(), Some((3, 3)));
        for (caption, accessible) in [
            ("Ver", "Ver documento"),
            ("காண்க", "ஆவணத்தைக் காண்க"),
            ("عرض", "عرض المستند"),
            ("תצוגה", "הצגת המסמך"),
            ("View", "View document"),
        ] {
            reader.switch_language();
            reader.frame();
            assert!(reader.view.composing());
            assert_eq!(reader.view.selection(), selection);
            assert_eq!(reader.view.source().to_string(), "Next paragraph");
            assert_eq!(reader.ui.input().focus(), Some(reader.view.root()));
            assert_eq!(
                reader
                    .ui
                    .world
                    .resolve(reader.caption, Label::TEXT)
                    .unwrap()
                    .value,
                caption
            );
            assert!(
                reader
                    .tree(1.)
                    .nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(accessible)),
                "{accessible}"
            );
            let bounds = reader.ui.accessible_bounds(reader.view.root()).unwrap();
            assert_eq!(bounds.x, if reader.rtl() { 0. } else { reader.side });
            assert_eq!(
                fonts().paragraph(caption, 15., 1., 200.).missing,
                0,
                "{caption}"
            );
        }
        reader.view.preedit(&mut reader.ui, String::new(), None);
        reader.edit(Command::Undo);
        assert_eq!(reader.view.source().to_string(), "First paragraph");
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
        reader.request(document.id(), Action::Focus, None);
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
            reader.view.step_reading_focus(forward);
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
        let document = reader
            .tree(1.)
            .nodes
            .into_iter()
            .find(|(_, node)| node.role() == Role::Document)
            .unwrap()
            .0;
        reader.request(document, Action::ScrollDown, None);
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
        let tree = reader.tree(1.);
        let run = tree
            .nodes
            .iter()
            .find(|(_, node)| node.role() == Role::TextRun)
            .unwrap()
            .0;
        let position = |character_index| TextPosition {
            node: run,
            character_index,
        };
        reader.request(
            tree.focus,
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

#[test]
#[ignore = "release accessibility benchmark"]
fn phase27_profile() {
    use std::{hint::black_box, time::Instant};
    let blocks = std::env::var("SYNA_PROFILE_BLOCKS").map_or(1000, |value| value.parse().unwrap());
    for active in [false, true] {
        let mut reader = Reader::new("A paragraph with **formatting**.\n\n".repeat(blocks));
        reader.resize(Size {
            width: 860.,
            height: 600.,
        });
        reader.frame();
        if active {
            reader.accessibility(1.);
        }
        for case in ["idle", "animation", "scroll", "typing"] {
            if case == "typing" {
                reader.toggle();
                reader.frame();
            }
            let mut times = vec![];
            for step in 0..101 {
                let start = Instant::now();
                match case {
                    "animation" => {
                        if active {
                            black_box(reader.control_update());
                        }
                    }
                    "idle" => {
                        reader.frame();
                        if active {
                            assert!(reader.accessibility(1.).nodes.is_empty());
                        }
                    }
                    _ => {
                        if case == "scroll" {
                            reader.scroll(10.);
                        } else {
                            reader.edit(Command::Custom(if step % 2 == 0 {
                                Edit::Insert("x".into())
                            } else {
                                Edit::Backspace
                            }));
                        }
                        reader.frame();
                        if active {
                            black_box(reader.accessibility(1.));
                        }
                    }
                }
                if step > 0 {
                    times.push(start.elapsed());
                }
                reader
                    .extractor
                    .retire_through(reader.extractor.scene().epoch);
            }
            times.sort();
            println!("{blocks} blocks active {active} {case} p99 {:?}", times[98]);
        }
    }
}
