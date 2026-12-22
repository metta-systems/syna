#[path = "../src/behavior.rs"]
mod policy;

use policy::behavior;

mod markup;
#[cfg(feature = "reload")]
#[path = "../checks/development.rs"]
mod resources;

use {markup::Markup, syna_declarative::syntax::Expr};

mod application;
#[cfg(feature = "headless")]
#[path = "../checks/commands.rs"]
pub mod commands;
mod find;
#[cfg(feature = "headless")]
mod headless;
mod navigation;
#[cfg(all(feature = "reload", feature = "runtime"))]
mod reload;

#[cfg(test)]
use accesskit::{Action, ActionData, NodeId, Role, TextPosition, TextSelection, TreeUpdate};
#[cfg(test)]
use syna::accesskit::{Bridge, Update};
#[cfg(any(test, feature = "inspect"))]
use syna::edit::Edit;
#[cfg(test)]
use syna::edit::Movement;
#[cfg(test)]
use syna_markdown::Kind;
use {
    alloc::sync::Arc,
    core::time::Duration,
    syna::{
        a11y::Request,
        animation::Timing,
        edit::{Caret, Clipboard, Operation},
        extract::{Extractor, VisualRole},
        host::Presentation,
        prelude::*,
        scene::Transaction,
    },
    syna_markdown_view::MarkdownView,
};

#[path = "../src/fonts.rs"]
mod reader_fonts;

#[cfg(any(test, feature = "live-inspector"))]
pub(crate) use reader_fonts::fonts;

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
    trace: Option<Vec<String>>,
    #[cfg(feature = "inspect")]
    last_action: &'static str,
    #[cfg(feature = "inspect")]
    action: &'static str,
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

    sidebar: Container,
    button: Container,
    pub(super) view: Markup,
    toggle: Container,

    #[cfg(test)]
    status: Container,

    find: Option<find::Find>,
    language: usize,
    catalogs: [Option<Arc<syna::l10n::Catalog>>; LANGUAGES.len()],

    pub reduced: bool,
    pub smoke: bool,
    start_epoch: u64,
    dragging: bool,
    divider: markdown_common::Divider,
    window: Size,
    ime: bool,
    title_state: Option<(usize, bool)>,
    pub clipboard: Box<dyn Clipboard>,
    pub external: Option<String>,
    pub extractor: Extractor,
    size: Size,
    side: f32,
    outline_cursor: Option<u64>,
    outline: Vec<(usize, Entity)>,

    #[cfg(test)]
    pub bridge: Bridge,
}

impl Reader {
    #[cfg(any(test, feature = "desktop"))]
    pub fn new(source: String) -> Self {
        static GENDER: std::sync::LazyLock<&str> =
            std::sync::LazyLock::new(|| if fastrand::bool() { "female" } else { "male" });
        Self::with_gender(source, &GENDER)
    }

    fn with_gender(source: String, gender: &str) -> Self {
        let mut ui = Ui::default();
        reader_fonts::install(&mut ui);
        let root = ui.container(Stack::default());

        let view = Markup::new(&mut ui, root, source, gender);
        let sidebar = Container(
            view.screen
                .typed_export::<Flex>("outline", "column")
                .unwrap()
                .entity,
        );
        let status = Container(
            view.screen
                .typed_export::<Flex>("status", "column")
                .unwrap()
                .entity,
        );
        let theme_button = view.control("theme");
        let type_button = view.control("type");
        let toggle = view.control("mode");
        let button = view.control("top");
        ui.world
            .set(view.root(), LayoutStyle::DIRECTION, Direction::Ltr)
            .unwrap();
        ui.world.set_style(status.0, TextStyle::SIZE, 13.).unwrap();
        ui.world
            .bind(status.0, TextStyle::COLOR, move |context| {
                context.property(root.0, Theme::TEXT)
            })
            .unwrap();
        animate(&mut ui, toggle.0);
        let mut reader = Self {
            trace: None,
            #[cfg(feature = "inspect")]
            last_action: "update",
            #[cfg(feature = "inspect")]
            action: "update",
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

            sidebar,
            button,
            toggle,

            #[cfg(test)]
            status,

            find: None,
            language: 0,
            catalogs: Default::default(),

            view,
            reduced: true,
            smoke: false,
            start_epoch: 0,
            dragging: false,
            divider: Default::default(),
            window: Size::default(),
            ime: false,
            title_state: None,
            clipboard: Box::<syna::host::MemoryClipboard>::default(),
            external: None,
            extractor: Extractor::default(),
            size: Size::default(),
            side: 0.,
            outline_cursor: None,
            outline: vec![],

            #[cfg(test)]
            bridge: Bridge::default(),
        };
        reader.set_language(0);
        reader
    }

    pub fn switch_colors(&mut self) {
        if let Some(trace) = &mut self.trace {
            trace.push(format!("reader theme => dark={}", !self.dark));
        }
        #[cfg(feature = "inspect")]
        {
            self.action = "palette";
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
        self.set_language(behavior::next_language(self.language, LANGUAGES.len()) % LANGUAGES.len())
    }

    fn set_language(&mut self, language: usize) -> &'static str {
        if let Some(trace) = &mut self.trace {
            trace.push(format!("reader language => {}", LANGUAGES[language].0));
        }
        self.language = language;
        let (locale, resource) = LANGUAGES[self.language];
        let catalog = self.catalogs[self.language].get_or_insert_with(|| {
            Arc::new({
                let parsed = syna::l10n::Catalog::new(locale, resource, markdown_common::KEYS);
                #[cfg(feature = "reload")]
                let parsed =
                    parsed.or_else(|_| syna::l10n::Catalog::new(locale, "", markdown_common::KEYS));
                parsed.expect("validated reader catalog")
            })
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
        {
            self.action = "text scale";
        }
        self.large = !self.large;
        self.ui
            .world
            .set_theme(Theme::SCALE, Some(if self.large { 1.25 } else { 1. }))
            .unwrap();
    }

    fn style_chrome(&mut self, colors: Colors) {
        let pane = self
            .view
            .screen
            .typed_export::<Stack>("pane", "stack")
            .unwrap()
            .entity;
        let handle = self
            .view
            .screen
            .typed_export::<Absolute>("divider", "absolute")
            .unwrap()
            .entity;
        fill(&mut self.ui, self.root.0, 0x343b41ff);
        fill(&mut self.ui, pane, colors.surface);
        fill(&mut self.ui, handle, 0x729995ff);
        fill(&mut self.ui, self.sidebar.0, behavior::panel(colors.panel));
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
            let style = syna::style::Style::resolve(
                &self.ui.world,
                part.0,
                "toolbar-button",
                syna::style::State {
                    focused: self.ui.input().focus() == Some(part.0),
                    ..Default::default()
                },
            );
            let background = style
                .background
                .map_or(background, |value| value.resolve(&colors));
            let foreground = style
                .color
                .map_or(foreground, |value| value.resolve(&colors));
            let (background, foreground) = if self.ui.input().focus() == Some(part.0) {
                (colors.focus, Colors::LIGHT.text)
            } else {
                (background, foreground)
            };
            fill(&mut self.ui, part.0, background);
            let label = self.view.caption(part.0);
            self.ui
                .world
                .set_style(label, TextStyle::COLOR, foreground)
                .unwrap();
        }
    }

    pub fn edit(&mut self, operation: Operation) -> bool {
        #[cfg(feature = "inspect")]
        {
            self.action = match &operation {
                Command::Custom(Edit::Insert(_)) => "insert",
                Command::Custom(Edit::Newline) => "newline",
                Command::Custom(Edit::Backspace) => "backspace",
                Command::Undo => "undo",
                Command::Redo => "redo",
                Command::Paste => "paste",
                _ => "command",
            };
        }
        let owner = self.view.root();
        let name = self.trace.as_ref().map(|_| format!("{operation:?}"));
        let mut services = self.view.screen.services();
        services.focus(&mut self.ui, owner);
        let (status, outcome) =
            services.dispatch(&mut self.ui, owner, operation, self.clipboard.as_mut());
        if let (Some(trace), Some(name)) = (&mut self.trace, name) {
            trace.push(format!("document {name} => {status:?} {outcome:?}"));
        }
        outcome == syna::edit::Outcome::Changed
    }

    pub fn toggle(&mut self) {
        if let Some(trace) = &mut self.trace {
            trace.push(format!(
                "document toggle => editing={}",
                !self.view.editing()
            ));
        }
        if !self.view.editing()
            && self.view.selection() == (Caret::default(), Caret::default())
            && self.offset() > 0.
        {
            self.view.point(&mut self.ui, [0., 0.], false);
        }
        let editing = !self.view.editing();
        self.view.set_editing(&mut self.ui, editing);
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
        if extend && self.find_focused() {
            self.field_point(point, true);
            return;
        }
        if extend && point[1] < 0. {
            self.scroll(-20.);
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
        if let Some(trace) = &mut self.trace {
            trace.push(format!("outline navigate({index}) => document"));
        }
        self.view.focus(&mut self.ui);
        self.view.focus_heading(index);
    }

    pub fn focus_visible_text(&mut self) {
        self.view.focus_visible_text();
    }

    pub fn scroll(&mut self, delta: f32) {
        self.view.scroll(delta);
        if let Some(trace) = &mut self.trace {
            trace.push(format!(
                "document scroll({delta}) => {}",
                self.view.offset()
            ));
        }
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
        self.size.height
            - self
                .ui
                .layout
                .allocated_slot(self.view.root())
                .map_or(0., |slot| slot.size.height)
    }

    fn stop_drag(&mut self) {
        self.dragging = false;
        self.divider.cancel();
    }

    fn move_split(&mut self, x: f32) -> bool {
        if !self.divider.drag(x) {
            return false;
        }
        self.resize(self.window);
        true
    }

    fn toggle_split(&mut self) {
        self.stop_drag();
        self.divider.toggle(self.window.width);
        self.resize(self.window);
    }

    pub fn resize(&mut self, window: Size) {
        self.window = window;
        let size = Size {
            width: self.divider.resize(window.width),
            ..window
        };
        if self.size != size {
            self.size = size;
            self.ui
                .world
                .set_signal(self.view.width, size.width)
                .unwrap();
        }
    }

    fn update_outline(
        ui: &mut Ui,
        view: &mut Markup,
        sidebar: Container,
        outline: &mut Vec<(usize, Entity)>,
        outline_cursor: &mut Option<u64>,
        colors: Colors,
    ) {
        let active = view.active_heading();
        let size = ui
            .layout
            .allocated_slot(sidebar.0)
            .map(|slot| slot.size)
            .unwrap_or_default();
        let count = if size.width > 0. {
            ((size.height - 90.) / 40.) as usize
        } else {
            0
        };
        let available = count > 0 && !view.heading_blocks().is_empty();
        if available
            != ui
                .world
                .get::<syna::input::Interactive>(sidebar.0)
                .is_some()
        {
            if available {
                ui.world
                    .insert(sidebar.0, syna::input::Interactive::default())
                    .unwrap();
            } else {
                if ui.input().focus() == Some(sidebar.0) {
                    view.focus(ui);
                }
                ui.world.remove::<syna::input::Interactive>(sidebar.0);
            }
        }
        let cursor = if (ui.input().focus() == Some(sidebar.0)) && available {
            let index = outline_cursor
                .and_then(|key| {
                    view.heading_blocks()
                        .iter()
                        .position(|&block| view.key(block) == key)
                })
                .unwrap_or(active);
            *outline_cursor = Some(view.key(view.heading_blocks()[index]));
            Some(index)
        } else {
            *outline_cursor = None;
            None
        };
        let start = cursor
            .unwrap_or(active)
            .saturating_sub(count / 2)
            .min(view.heading_blocks().len().saturating_sub(count));
        let range = start..(start + count).min(view.heading_blocks().len());
        if !outline.iter().map(|&(index, _)| index).eq(range.clone())
            || outline.iter().any(|&(index, entity)| {
                let block = view.heading_blocks()[index];
                !matches!(
                    view.screen.event(ui, entity, "click"),
                    Some((_, [Expr::Id(id)])) if *id == view.key(block)
                ) || ui.world.get::<Label>(entity).is_none_or(|label| {
                    label.text() != short_title(&view.document().blocks[block].text)
                })
            })
        {
            let headings = range
                .clone()
                .map(|index| {
                    let block = view.heading_blocks()[index];
                    [
                        ("id".into(), Expr::Id(view.key(block))),
                        (
                            "title".into(),
                            Expr::Text(short_title(&view.document().blocks[block].text)),
                        ),
                    ]
                    .into()
                })
                .collect();
            view.visible.replace(ui, headings).unwrap();
            view.screen.flush(ui).unwrap();
            let order = ui
                .world
                .children(sidebar.0)
                .filter(|entity| view.screen.event(ui, *entity, "click").is_some());
            *outline = range.zip(order).collect();
        }
        for &(index, entity) in outline.iter() {
            fill(
                ui,
                entity,
                if cursor == Some(index) {
                    colors.focus
                } else {
                    0
                },
            );
            ui.world
                .set_style(
                    entity,
                    PaintStyle::OFFSET,
                    [if index == active { 9. } else { 0. }, 0.],
                )
                .unwrap();
            ui.world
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
        if self.field_point(point, false) {
            return true;
        }
        let target = self
            .ui
            .world
            .parent(self.theme_button.0)
            .and_then(|toolbar| {
                self.ui.world.children(toolbar).rev().find(|&owner| {
                    self.view.screen.event(&self.ui, owner, "click").is_some()
                        && if owner == self.toggle.0 {
                            self.hit(owner, point)
                        } else {
                            self.ui.input().contains_point(owner, point)
                        }
                })
            })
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

    #[cfg(any(test, feature = "desktop"))]
    pub fn frame(&mut self) -> Option<Transaction> {
        self.frame_stats().0
    }

    #[cfg(any(test, feature = "desktop"))]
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
        let mut frame = syna::animation::Frame::new(now, reduced);
        self.view.screen.update(&mut self.ui, &mut frame).unwrap();
        let colors = Colors::resolve(&self.ui.world, self.root.0);
        self.style_chrome(colors);
        self.layout_find(colors);
        let document = self.view.root();
        let previous = self.ui.layout.allocated_slot(document);
        if previous.is_some() {
            Self::update_outline(
                &mut self.ui,
                &mut self.view,
                self.sidebar,
                &mut self.outline,
                &mut self.outline_cursor,
                colors,
            );
        }
        let stats = self
            .ui
            .update_frame_with_layout(
                Rect {
                    size: self.window,
                    ..Default::default()
                },
                frame,
                |ui| {
                    let changed = self.view.screen.after_layout(ui)?;
                    let slot = ui.layout.allocated_slot(document);
                    if previous != slot {
                        self.side = ui
                            .layout
                            .allocated_slot(self.sidebar.0)
                            .map_or(0., |area| area.size.width);
                        Self::update_outline(
                            ui,
                            &mut self.view,
                            self.sidebar,
                            &mut self.outline,
                            &mut self.outline_cursor,
                            colors,
                        );
                        ui.world
                            .commit()
                            .map_err(syna::core::UpdateError::Binding)?;
                    }
                    Ok(changed || previous != slot)
                },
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
            history.action = self.action;
            history.capture_frame(
                &self.ui.world,
                subject,
                &self.ui.layout,
                &stats,
                &self.extractor,
                transaction.as_ref(),
            );
        }
        #[cfg(feature = "inspect")]
        {
            self.last_action = core::mem::replace(&mut self.action, "update");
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
        ];
        let cursor = self.outline_index();
        let outline = self
            .outline
            .iter()
            .map(|&(index, entity)| {
                let title = &self.view.document().blocks[self.view.heading_blocks()[index]].text;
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
            controls
                .into_iter()
                .chain(self.view.screen.providers_for(&self.ui, Some(window)))
                .chain(outline),
        )
    }

    #[cfg(test)]
    pub fn accessibility(&mut self, scale: f64) -> Update {
        let (title, providers) = self.providers(&self.bridge.window);
        self.ui
            .accessibility(&mut self.bridge.window, &title, providers);
        self.bridge.update(scale)
    }

    #[cfg(test)]
    pub fn control_update(&mut self) -> Update {
        let changes = core::iter::once(self.toggle.0)
            .chain(self.outline.iter().map(|&(_, entity)| entity))
            .map(|entity| (entity, self.displayed(entity).unwrap_or_default()))
            .collect::<Vec<_>>();
        self.bridge.geometry(changes)
    }

    pub fn dispatch_access(&mut self, request: Request) {
        let owner = request.owner;
        if owner == self.view.root() || self.find.as_ref().is_some_and(|find| find.field == owner) {
            if let syna::components::AccessResult::Open(_) = self
                .view
                .screen
                .services()
                .accessible_request(&mut self.ui, request, self.clipboard.as_mut())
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
include!("../checks/reader.rs");

#[cfg(test)]
impl Reader {
    fn mode_label(&self) -> Entity {
        self.view.caption(self.toggle.0)
    }

    fn count_label(&self) -> Entity {
        self.view
            .screen
            .export::<LabelHandle>("count")
            .unwrap()
            .entity
    }
}
