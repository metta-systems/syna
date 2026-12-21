#[path = "../../markdown-common/src/behavior.rs"]
mod policy;

use policy::behavior;

mod application;
#[cfg(feature = "headless")]
#[path = "../../markdown-common/checks/commands.rs"]
pub mod commands;
mod find;
mod screen;
mod split;

use {
    screen::{DocumentTree, Screen},
    syna_flutters::{Tree, Widget},
    syna_text_field::MountedField,
};

#[cfg(feature = "headless")]
mod headless;
mod navigation;
#[cfg(feature = "reload")]
#[path = "../../markdown-common/checks/development.rs"]
mod resources;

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

#[path = "../../markdown-common/src/fonts.rs"]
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

fn short_title(title: &str) -> String {
    let mut short = title.chars().take(23).collect::<String>();
    if short.len() < title.len() {
        short.push('…');
    }
    short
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
    sidebar: Container,
    button: Container,
    pub view: DocumentTree,
    toggle: Container,
    #[cfg(test)]
    status: Container,
    #[cfg(test)]
    rebuilds: usize,
    previous: Option<screen::Inputs>,
    find: Option<find::Find>,

    gender: String,
    language: usize,
    catalogs: [Option<Arc<syna::l10n::Catalog>>; LANGUAGES.len()],

    pub reduced: bool,
    pub smoke: bool,
    start_epoch: u64,
    dragging: bool,
    divider: markdown_common::Divider,
    window: Size,
    split: Option<split::Split>,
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

        let mut tree = Tree::new(root);
        tree.rebuild(
            &mut ui,
            Widget::stateful(Screen {
                source: core::cell::Cell::new(Some(source)),
                gender: gender.to_owned(),
                ..Default::default()
            }),
        );

        let part = |key| Container(tree.entity(key).unwrap());
        let sidebar = part("outline");
        let status = part("status");
        let theme_button = part("theme");
        let type_button = part("type");
        let toggle = part("mode");
        let button = part("top");

        for (part, size) in [
            (theme_button, 15.),
            (type_button, 16.),
            (toggle, 15.),
            (button, 22.),
        ] {
            ui.world
                .insert(part.0, syna::input::Interactive::default())
                .unwrap();
            let caption = ui.world.children(part.0).next().unwrap();
            ui.world.set_style(caption, TextStyle::SIZE, size).unwrap();
        }
        ui.world.set_style(status.0, TextStyle::SIZE, 13.).unwrap();
        ui.world
            .bind(status.0, TextStyle::COLOR, move |context| {
                context.property(root.0, Theme::TEXT)
            })
            .unwrap();
        animate(&mut ui, toggle.0);

        let view = DocumentTree { tree };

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
            ui,
            sidebar,
            button,
            toggle,
            #[cfg(test)]
            status,
            #[cfg(test)]
            rebuilds: 0,
            previous: None,
            find: None,
            gender: gender.to_owned(),
            language: 0,
            catalogs: Default::default(),
            view,
            reduced: true,
            smoke: false,
            start_epoch: 0,
            dragging: false,
            divider: Default::default(),
            window: Size::default(),
            split: None,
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
        let dark = !self.dark;
        if let Some(trace) = &mut self.trace {
            trace.push(format!("reader theme => dark={dark}"));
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
        self.previous = None;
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
        fill(&mut self.ui, self.root.0, colors.surface);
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
            let label = self.ui.world.children(part.0).next().unwrap();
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
        let mut services = self.view.tree.services();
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
        if extend
            && let Some(field) = self.view.tree.component_mut::<MountedField>("find")
            && field.focused(&self.ui)
        {
            field.point(&mut self.ui, point, true, self.clipboard.as_mut());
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
        footer_height(self.size.width)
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
        if let Some(shell) = self.split.take() {
            shell.unmount(&mut self.ui, self.root);
        } else {
            self.split = Some(split::Split::mount(&mut self.ui, self.root));
        }
        self.resize(self.window);
    }

    pub fn resize(&mut self, window: Size) {
        self.window = window;
        let size = Size {
            width: self.divider.resize(window.width),
            ..window
        };
        if let Some(shell) = &self.split {
            self.ui.world.set_signal(shell.width, size.width).unwrap();
        }
        if self.size == size {
            return;
        }

        self.size = size;
        self.side = if size.width >= 740. { 224. } else { 0. };
        self.view.resize(
            &mut self.ui,
            Size {
                width: size.width - self.side,
                height: (size.height - footer_height(size.width)).max(1.),
            },
        );
    }

    fn rebuild_screen(&mut self, colors: Colors) {
        let active = self.view.active_heading();
        let count = if self.side > 0. {
            ((self.size.height - 90.) / 40.) as usize
        } else {
            0
        };
        let available = count > 0 && !self.view.heading_blocks().is_empty();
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
            self.outline_cursor = Some(self.view.key(self.view.heading_blocks()[index]));
            Some(index)
        } else {
            self.outline_cursor = None;
            None
        };
        let start = cursor
            .unwrap_or(active)
            .saturating_sub(count / 2)
            .min(self.view.heading_blocks().len().saturating_sub(count));
        let range = start..(start + count).min(self.view.heading_blocks().len());

        let inputs = screen::Inputs {
            outlined: self.side > 0.,
            compact: self.size.width < COMPACT_WIDTH,
            words: self.view.word_count(),
            editing: self.view.editing(),
            find: self.find.as_ref().map(|find| find.missed),
            headings: range
                .clone()
                .map(|index| {
                    let block = &self.view.document().blocks[self.view.heading_blocks()[index]];
                    (index, short_title(&block.text))
                })
                .collect(),
        };

        if self.previous.as_ref() != Some(&inputs) {
            let screen = Screen {
                inputs: inputs.clone(),
                gender: self.gender.clone(),
                ..Default::default()
            };
            self.view
                .tree
                .rebuild(&mut self.ui, Widget::stateful(screen));
            #[cfg(test)]
            {
                self.rebuilds += 1;
            }
            self.previous = Some(inputs);
            self.outline = range
                .map(|index| {
                    (
                        index,
                        self.view.tree.entity(&format!("heading-{index}")).unwrap(),
                    )
                })
                .collect();
        }

        for &(index, entity) in &self.outline {
            if self.ui.world.get::<Transitions>(entity).is_none() {
                self.ui
                    .world
                    .set_style(entity, TextStyle::SIZE, 14.)
                    .unwrap();
                self.ui
                    .world
                    .set(entity, TextStyle::SINGLE_LINE, true)
                    .unwrap();
                self.ui
                    .world
                    .set_style(entity, PaintStyle::GROUP_OPACITY, 1.)
                    .unwrap();
                animate(&mut self.ui, entity);
            }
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
        if let Some(field) = self.view.tree.component_mut::<MountedField>("find")
            && field.point(&mut self.ui, point, false, self.clipboard.as_mut())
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
        self.view.update_at(&mut self.ui, now).unwrap();
        let colors = Colors::resolve(&self.ui.world, self.root.0);
        self.style_chrome(colors);
        self.rebuild_screen(colors);
        self.layout_find(colors);
        let stats = self
            .ui
            .update(
                Rect {
                    size: self.window,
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
            self.view.accessibility_update(&self.ui, window),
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
            controls.into_iter().chain(outline).chain(
                self.view
                    .tree
                    .component::<MountedField>("find")
                    .and_then(|field| field.accessibility(&self.ui)),
            ),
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
        if let Some(field) = self.view.tree.component_mut::<MountedField>("find")
            && owner == field.root()
        {
            field.accessible_request(&mut self.ui, request, self.clipboard.as_mut());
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

#[cfg(test)]
impl Reader {
    fn mode_label(&self) -> Entity {
        self.ui.world.children(self.toggle.0).next().unwrap()
    }

    fn count_label(&self) -> Entity {
        self.view.tree.entity("words").unwrap()
    }
}
