mod markup;
use markup::Markup;
use syna_declarative::syntax::Expr;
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

pub(crate) fn fonts() -> Text {
    let data: [Arc<[u8]>; 7] = [
        dejavu::sans::regular().into(),
        dejavu::sans::bold().into(),
        dejavu::sans::oblique().into(),
        dejavu::sans::bold_oblique().into(),
        epaint_default_fonts::HACK_REGULAR.into(),
        epaint_default_fonts::NOTO_EMOJI_REGULAR.into(),
        include_bytes!("../../common/fonts/NotoSansTamil.ttf")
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
use markdown_common::LANGUAGES;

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
    markup: Markup,
    toolbar: syna_declarative::template::Children,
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
    keyed: syna_declarative::template::Children,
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

        let mut markup = Markup::new(gender);

        let grid = root.child(&mut ui, markup.layout());
        let outline = markup.outline();
        let sidebar = grid.child(
            &mut ui,
            Flex {
                padding: Insets {
                    top: outline.number("top"),
                    left: outline.number("left"),
                    right: outline.number("right"),
                    bottom: 0.,
                },
                gap: outline.number("gap"),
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
                GridPlacement::cell(0, markup.view().number("grid.column") as usize),
            )
            .unwrap();
        let controls = root.child(&mut ui, Absolute::default());
        let mut toolbar = syna_declarative::template::Children::default();
        toolbar.reconcile(
            &mut ui,
            controls,
            markup.controls(),
            |ui, parent, node| {
                let part = parent.child(
                    ui,
                    Flex {
                        justify: Justify::Center,
                        align: Align::Center,
                        gap: if node.name == "row" {
                            node.number("gap")
                        } else {
                            0.
                        },
                        ..Default::default()
                    },
                );
                if node.name == "button" {
                    ui.world
                        .insert(part.0, syna::input::Interactive::default())
                        .unwrap();
                    let caption = label(ui, part, "", node.number("size"), Colors::LIGHT.surface);
                    ui.bind_message(LabelHandle(caption), node.message("text"));
                }
                part.0
            },
            |ui, entity, node| {
                ui.world
                    .set(
                        entity,
                        Attached::<AbsolutePlacement>::VALUE,
                        node.absolute_placement(),
                    )
                    .unwrap();
            },
        );
        let part = |key: &str| Container(toolbar.entity(key).expect("missing reader control"));
        let theme_button = part("theme");
        let type_button = part("type");
        let toggle = part("mode");
        let caption = ui.world.children(toggle.0).next().unwrap();
        let button = part("top");
        let status = part("status");
        let last_count = view.word_count();
        markup.set("document.words", Expr::Number(last_count as f32));
        let (words, credit) = markup.labels(&mut ui, status);
        ui.world.set_style(status.0, TextStyle::SIZE, 13.).unwrap();
        ui.world
            .bind(status.0, TextStyle::COLOR, move |context| {
                context.property(root.0, Theme::TEXT)
            })
            .unwrap();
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
            markup,
            toolbar,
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
            keyed: Default::default(),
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
                syna::l10n::Catalog::new(locale, resource, markdown_common::KEYS)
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
        if extend && point[1] > self.size.height - self.footer() {
            self.scroll(20.);
        }
        let local = [
            (point[0] - self.document_left()).clamp(0., (self.size.width - self.side - 1.).max(0.)),
            point[1].clamp(0., (self.size.height - self.footer() - 1.).max(0.)),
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
    fn footer(&self) -> f32 {
        self.markup.view().number("footer")
    }
    pub fn resize(&mut self, size: Size) {
        if self.size == size {
            return;
        }

        let changed = self.size.width != size.width;
        self.size = size;
        if changed {
            self.markup.set("viewport.width", Expr::Number(size.width));
            self.ui
                .world
                .set(
                    self.status.0,
                    Attached::<AbsolutePlacement>::VALUE,
                    self.markup.placement(),
                )
                .unwrap();
            let grid = self.markup.layout();
            let Track::Fixed(side) = grid.columns[0] else {
                panic!("expected fixed outline width")
            };
            self.side = side;
            self.ui
                .world
                .set(self.grid.0, LayoutStyle::CONTAINER, grid.into())
                .unwrap();
        }
        let footer = self.footer();
        self.view.resize(
            &mut self.ui,
            Size {
                width: size.width - self.side,
                height: (size.height - footer).max(1.),
            },
        );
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
        if !self
            .outline
            .iter()
            .map(|&(index, _)| index)
            .eq(range.clone())
            || self.outline.iter().any(|&(index, entity)| {
                let block = self.view.headings()[index].0;
                self.keyed.entity(&self.view.key(block).to_string()) != Some(entity)
                    || self.ui.world.get::<Label>(entity).is_none_or(|label| {
                        label.text() != short_title(&self.view.document().blocks[block].text)
                    })
            })
        {
            let headings = range
                .clone()
                .map(|index| {
                    let block = self.view.headings()[index].0;
                    [
                        ("id".into(), Expr::Id(self.view.key(block))),
                        (
                            "title".into(),
                            Expr::Text(short_title(&self.view.document().blocks[block].text)),
                        ),
                    ]
                    .into()
                })
                .collect();
            self.markup.headings(headings);
            let order = self.keyed.reconcile(
                &mut self.ui,
                self.sidebar,
                self.markup.outline(),
                |ui, parent, row| {
                    let Expr::Text(title) = &row.properties["text"] else {
                        unreachable!()
                    };
                    let entity = label(ui, parent, title, 14., colors.text);
                    ui.world.set(entity, TextStyle::SINGLE_LINE, true).unwrap();
                    ui.world
                        .set_style(entity, PaintStyle::GROUP_OPACITY, 1.)
                        .unwrap();
                    animate(ui, entity);
                    entity
                },
                |ui, entity, row| {
                    let Expr::Text(title) = &row.properties["text"] else {
                        unreachable!()
                    };
                    if ui.world.get::<Label>(entity).unwrap().text() != title {
                        ui.world.set(entity, Label::TEXT, title.clone()).unwrap();
                    }
                },
            );
            self.outline = range.zip(order).collect();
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
            && point[1] < self.size.height - self.footer()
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
            self.markup
                .set("document.words", Expr::Number(count as f32));
            if let Some((words, _)) = self.status_labels {
                self.ui.bind_message(
                    words,
                    self.markup.status().child("count").unwrap().message("text"),
                );
            }
        }
        if self.caption_editing != self.view.editing() {
            self.caption_editing = self.view.editing();
            self.markup
                .set("document.editing", Expr::Bool(self.caption_editing));
            self.ui.bind_message(
                LabelHandle(self.caption),
                self.markup.control("mode").message("text"),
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
include!("../../markdown-common/checks/reader.rs");
