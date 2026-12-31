#[cfg(feature = "dev")]
mod checkpoint;
mod policy;

use {
    alloc::{
        collections::{BTreeMap, BTreeSet},
        sync::Arc,
    },
    core::time::Duration,
    syna::{
        animation::Frame, assets::Image, extract::Extractor, prelude::*, scene::Transaction,
        text::Text,
    },
};

#[path = "../../common/avatar.rs"]
mod avatar;
#[cfg(test)]
#[path = "chat/avatar.rs"]
mod avatar_tests;

use avatar::Avatar;

mod application;
mod editing;
#[cfg(feature = "headless")]
mod headless;
pub mod menu;

use {
    editing::height,
    menu::{Menu, MessageCommand},
};

const LANGUAGES: [(&str, &str); 5] = [
    ("en", include_str!("../locales/source.ftl")),
    ("es", include_str!("../locales/es.ftl")),
    ("ta", include_str!("../locales/ta.ftl")),
    ("ar", include_str!("../locales/ar.ftl")),
    ("he", include_str!("../locales/he.ftl")),
];

fn summary_message(count: usize) -> syna::l10n::Message {
    tr!("{count} messages  ·  F2 to edit  ·  Right-click")
}

pub const HEADER: f32 = 68.;
const MESSAGES: [(&str, &str, Option<usize>); 8] = [
    (
        "Mira",
        "Made it to the lake just before sunset. The whole valley turned gold.",
        Some(0),
    ),
    ("Noah", "That reflection!", None),
    (
        "Iris",
        "Can we go back tomorrow? I want to try the trail along the north shore. There’s a little lookout just beyond the old footbridge.",
        None,
    ),
    ("Mira", "Yes! Let’s meet by the boat house at six.", None),
    (
        "Noah",
        "Same spot, two hours later. Look at that moon.",
        Some(1),
    ),
    ("Iris", "I’ll bring coffee and a spare tripod.", None),
    (
        "Noah",
        "The forecast looks good until noon. We should have the ridge to ourselves if we leave early enough.",
        None,
    ),
    ("Mira", "See you there.", None),
];
const ALT: [&str; 2] = ["Sunset over the lake", "Moonlit mountain ridge"];

fn message(key: u64) -> (&'static str, &'static str, Option<usize>) {
    MESSAGES[key as usize % MESSAGES.len()]
}

pub(crate) fn fonts() -> Text {
    let data: [Arc<[u8]>; 4] = [
        dejavu::sans::regular().into(),
        include_bytes!("../../common/fonts/NotoSansTamil.ttf")
            .as_slice()
            .into(),
        epaint_default_fonts::HACK_REGULAR.into(),
        epaint_default_fonts::NOTO_EMOJI_REGULAR.into(),
    ];
    Text::new(data, 2 * 1024 * 1024).unwrap()
}

fn fill(ui: &mut Ui, entity: Entity, color: u32) {
    ui.world
        .set(
            entity,
            PaintStyle::BACKGROUND,
            Background {
                bounds: None,
                color,
            },
        )
        .unwrap();
}

fn item(ui: &mut Ui, entity: Entity, style: FlexItem) {
    ui.world
        .set(entity, Attached::<FlexItem>::VALUE, style)
        .unwrap();
}

fn label(ui: &mut Ui, parent: Container, text: &str, size: f32, color: u32) -> Entity {
    let entity = parent.label(ui, text).0;
    ui.world.set(entity, TextStyle::SIZE, size).unwrap();
    ui.world.set(entity, TextStyle::COLOR, color).unwrap();
    entity
}

#[derive(Clone, Copy, Debug)]
struct MessageRow {
    key: u64,
    photo: Option<Entity>,
    avatar: Avatar,
    title: Entity,
    body: Entity,
}

impl Component for MessageRow {}

fn photo_height(width: f32) -> f32 {
    ((width - 90.) * 96. / 360.).clamp(64., 220.)
}

fn mount(
    ui: &mut Ui,
    key: u64,
    images: &[Image; 2],
    selection: Signal<Option<u64>>,
    now: Duration,
) -> Container {
    let (sender, body, attachment) = message(key);
    let accent = match sender {
        "Mira" => 0xffb392ff,
        "Iris" => 0xc4b2ffff,
        _ => 0x72ddceff,
    };
    let row = ui.container(Flex {
        axis: Axis::Row,
        padding: Insets {
            left: 20.,
            right: 20.,
            top: 14.,
            bottom: 14.,
        },
        gap: 14.,
        ..Default::default()
    });
    ui.world
        .bind(row.0, PaintStyle::BACKGROUND, move |context| {
            Ok(Background {
                bounds: None,
                color: if context.read(selection)? == Some(key) {
                    0x24364bff
                } else {
                    0x131e2dff
                },
            })
        })
        .unwrap();
    let rail = row.child(ui, Flex::default());
    item(ui, rail.0, FlexItem::fixed(36.));
    let avatar = Avatar::mount(
        ui,
        rail,
        sender,
        accent,
        now + Duration::from_millis(90 * (key % 4)),
        Duration::from_millis(480 + 60 * (key % 5)),
    );
    item(ui, avatar.root, FlexItem::fixed(36.));
    let content = row.child(
        ui,
        Flex {
            gap: 6.,
            ..Default::default()
        },
    );
    item(ui, content.0, FlexItem::weighted(1.));
    let title = label(ui, content, "", 13., accent);
    item(ui, title, FlexItem::fixed(20.));
    let body = label(ui, content, body, 16., 0xe3ebf5ff);
    let photo = attachment.map(|index| {
        let photo = content.child(ui, Flex::default());

        images[index].bind(&mut ui.world, photo.0).unwrap();
        photo.0
    });
    ui.world
        .insert(
            row.0,
            MessageRow {
                key,
                photo,
                avatar,
                title,
                body,
            },
        )
        .unwrap();
    row
}

pub enum Smoke {
    Startup,
    Menu,
    Edit,
    Presented(u64),
}

pub struct Chat {
    active_pointer: Option<u64>,
    pub smoke: Option<Smoke>,
    title_changed: bool,
    #[cfg(test)]
    pub bridge: syna::accesskit::Bridge,
    pub ui: Ui,
    pub list: KeyedList,
    pub extractor: Extractor,
    pub deadline: Option<Duration>,
    size: Size,
    count: usize,
    overrides: BTreeMap<u64, String>,
    pub session: Option<editing::Session>,
    edit_serial: u64,
    clipboard: Box<dyn syna::edit::Clipboard>,
    summary: Entity,
    root: Entity,
    #[cfg(feature = "reload")]
    header_color: u32,
    language: usize,
    catalogs: [Option<Arc<syna::l10n::Catalog>>; LANGUAGES.len()],
    pub menu: Option<Menu>,
    pending_menu: Option<(u64, [f32; 2])>,
    selection: Signal<Option<u64>>,
    saved: BTreeSet<u64>,
    activated: Option<u64>,
    images: [Image; 2],
    measure: Text,
}

impl Chat {
    fn install_catalog(&mut self) {
        self.title_changed = true;
        let (locale, ftl) = LANGUAGES[self.language];
        let catalog = self.catalogs[self.language].get_or_insert_with(|| {
            let keys = include!("../locales/keys.rs");
            let parsed = syna::l10n::Catalog::new(locale, ftl, keys);
            #[cfg(feature = "reload")]
            let parsed = parsed.or_else(|_| syna::l10n::Catalog::new(locale, "", keys));
            Arc::new(parsed.expect("chat catalog"))
        });
        self.ui
            .world
            .set(self.root, Localization::CATALOG, Some(Arc::clone(catalog)))
            .unwrap();
    }

    pub fn window_title(&self) -> String {
        format!("Syna  /  {}", self.localized(tr!("Field notes")))
    }

    pub fn switch_language(&mut self) {
        self.language =
            policy::behavior::next_language(self.language, LANGUAGES.len()) % LANGUAGES.len();
        self.install_catalog();
    }

    pub fn localized(&self, message: syna::l10n::Message) -> String {
        self.ui
            .translate(self.root, &message)
            .expect("chat translation")
    }

    pub fn new(count: usize) -> Self {
        let mut ui = Ui::default();
        // Layout uses logical pixels. Both renderers apply the device scale.
        ui.layout.set_text(fonts(), 1.);
        let root = ui.column();
        fill(&mut ui, root.0, 0x131e2dff);
        let header = root.child(
            &mut ui,
            Flex {
                justify: Justify::Center,
                padding: Insets {
                    left: 20.,
                    ..Default::default()
                },
                gap: 3.,
                ..Default::default()
            },
        );
        item(&mut ui, header.0, FlexItem::fixed(HEADER));
        fill(&mut ui, header.0, policy::behavior::panel(0x0b1320ff));
        label(&mut ui, header, "#  field-notes", 20., 0x88e4cfff);
        let summary = label(&mut ui, header, "", 12., 0xa7bad0ff);
        ui.bind_message(LabelHandle(summary), summary_message(count));
        let list = KeyedList::new(&mut ui);
        ui.world.attach(root.0, list.root.0).unwrap();
        ui.world
            .insert(list.root.0, syna::input::Interactive::default())
            .unwrap();
        item(&mut ui, list.root.0, FlexItem::weighted(1.));
        let selection = ui.world.signal(None);
        let images = [
            ui.assets
                .image(&mut ui.world, "postcard", super::landscape::postcard(false)),
            ui.assets
                .image(&mut ui.world, "night", super::landscape::postcard(true)),
        ];
        let mut chat = Self {
            active_pointer: None,
            ui,
            smoke: None,
            title_changed: true,
            #[cfg(test)]
            bridge: Default::default(),
            list,
            extractor: Extractor::default(),
            deadline: None,
            size: Size::default(),
            count,
            overrides: BTreeMap::new(),
            session: None,
            edit_serial: 0,
            clipboard: Box::<syna_host_winit::SystemClipboard>::default(),
            summary,
            root: root.0,
            #[cfg(feature = "reload")]
            header_color: 0x0b1320ff,
            language: 0,
            catalogs: Default::default(),
            menu: None,
            pending_menu: None,
            selection,
            saved: BTreeSet::new(),
            activated: None,
            images,
            measure: fonts(),
        };
        chat.install_catalog();
        chat
    }

    pub fn resize(&mut self, size: Size) {
        if size == self.size {
            return;
        }
        let viewport = Size {
            height: (size.height - HEADER).max(0.),
            ..size
        };
        let first = self.size == Size::default();
        let width_changed = self.size.width != size.width;
        self.size = size;
        if first {
            self.list
                .replace((0..self.count as u64).map(|key| (key, height(key, size.width, 20.))));
            self.list.invalidate_heights();
        }
        self.list.resize_window(viewport, ListAnchor::FollowEnd);
        if width_changed && let Some(session) = &mut self.session {
            session
                .field
                .reflow(&mut self.ui, 16., (size.width - 90.).max(1.));
            self.refresh_edit(false);
        }
        self.measure_rows(None);
    }

    fn measure_rows(&mut self, now: Option<Duration>) {
        let width = self.size.width;
        let mut measure = |key| {
            let text = self
                .overrides
                .get(&key)
                .map_or_else(|| message(key).1, String::as_str);
            let paragraph = self.measure.paragraph(text, 16., 1., (width - 90.).max(1.));
            height(key, width, paragraph.size.height)
        };
        // Use existing avatar ticks for offscreen work. A static chat doesn't
        // need to wake up just to refine estimates for distant messages.
        if let Some(now) = now {
            self.list.refine(now, 8, &mut measure);
        }
        self.list.measure_window(2, measure);
    }

    pub fn window_focus(&mut self, focused: bool, at: Duration) {
        if !focused {
            self.active_pointer = None;
        }
        if !focused && let Some(session) = &mut self.session {
            session.dragging = false;
            self.compose("", None, false);
        }
        self.action(ListAction::Focus(focused));
        self.ui.dispatch(&InputEvent {
            at,
            modifiers: Modifiers::default(),
            input: Input::Focus(focused),
        });
        if focused && self.menu.is_none() {
            self.ui
                .change_focus(|input, world| input.focus_entity(world, self.list.root.0));
        }
    }

    pub fn action(&mut self, action: ListAction) {
        if matches!(action, ListAction::Focus(false)) {
            self.dismiss();
        }
        if self.menu.is_some() && !matches!(action, ListAction::Scroll(_)) {
            return;
        }
        if self.session.is_some()
            && !matches!(
                action,
                ListAction::Scroll(_) | ListAction::Focus(_) | ListAction::Reveal(_)
            )
        {
            return;
        }
        let activation = self.list.apply(action);
        self.activate(activation);
    }

    pub fn row_binding_count(&self) -> usize {
        self.list
            .rows()
            .map(|(key, _)| 1 + usize::from(message(key).2.is_some()))
            .sum()
    }

    fn row_at(&self, point: [f32; 2]) -> Option<(u64, Entity)> {
        self.list
            .rows()
            .filter(|(_, entity)| self.ui.input().contains_point(*entity, point))
            .last()
    }

    pub fn pointer(&mut self, x: f32, y: f32, down: bool) {
        if self.session.is_some() {
            self.edit_pointer([x, y], Some(down), false);
            return;
        }
        let key = self.row_at([x, y]).map(|(key, _)| key);
        let activation = self.list.pointer_on(key, down);
        self.activate(activation);
    }

    fn activate(&mut self, activation: Option<u64>) {
        if let Some(key) = activation {
            let operation = if self.saved.contains(&key) {
                Command::Custom(MessageCommand::RemoveSaved)
            } else {
                Command::Save
            };
            self.run_command(operation);
        }
    }

    pub fn semantics(&self) -> ListSemantics {
        self.list.semantics(|key| {
            let (sender, _, attachment) = message(key);
            let body = self.body(key);
            let image = attachment.map_or("", |index| ALT[index]);
            let state = if self.saved.contains(&key) {
                self.localized(tr!("Saved"))
            } else {
                self.localized(tr!("Unsaved"))
            };
            format!("{sender}, {body} {image} · {state}")
        })
    }

    pub fn frame(&mut self, now: Duration) -> Option<Transaction> {
        self.frame_at(now).transaction
    }

    fn frame_at(&mut self, now: Duration) -> syna::host::Frame {
        #[cfg(feature = "dev")]
        {
            let header = self.ui.world.parent(self.summary).unwrap();
            fill(
                &mut self.ui,
                header,
                policy::behavior::panel(self.header_color),
            );
        }
        let selection = self.selection;
        let previous = self.ui.world.signal_value(selection).copied().flatten();
        self.ui
            .world
            .set_signal(selection, self.list.selected())
            .unwrap();
        self.measure_rows(Some(now));
        self.list.reconcile(&mut self.ui, |ui, key| {
            let row = mount(ui, key, &self.images, selection, now);
            if let Some(text) = self.overrides.get(&key) {
                let label = ui.world.get::<MessageRow>(row.0).unwrap().body;
                ui.world.set(label, Label::TEXT, text.clone()).unwrap();
            }
            row
        });
        if let Some(session) = &mut self.session {
            let label = self
                .list
                .rows()
                .find(|(key, _)| *key == session.key)
                .map(|(_, entity)| self.ui.world.get::<MessageRow>(entity).unwrap().body);
            if label != session.label {
                session.label = label;
                session.dragging = false;
                if let Some(label) = label {
                    session.field.present(&mut self.ui, LabelHandle(label));
                }
            }
        }
        self.reconcile_menu();
        let mut frame = Frame::new(now, self.ui.reduced_motion);
        for (key, entity) in self.list.rows() {
            let mut row = *self.ui.world.get::<MessageRow>(entity).unwrap();
            if let Some(photo) = row.photo {
                item(
                    &mut self.ui,
                    photo,
                    FlexItem::fixed(photo_height(self.size.width)),
                )
            }
            let saved = if self
                .session
                .as_ref()
                .is_some_and(|session| session.key == key)
            {
                format!("  ·  {}", self.localized(tr!("Editing")))
            } else if self.saved.contains(&key) {
                format!("  ·  {}", self.localized(tr!("Saved")))
            } else {
                String::new()
            };
            let title = format!("{}   /   {:06}{saved}", message(key).0, key + 1);
            self.ui.world.set(row.title, Label::TEXT, title).unwrap();
            if self.activated == Some(key)
                || (previous.is_some()
                    && previous != self.list.selected()
                    && self.list.selected() == Some(key))
            {
                row.avatar.restart(now);
                self.ui.world.insert(entity, row).unwrap();
            }
            row.avatar.update(&mut self.ui, &mut frame);
        }
        self.activated = None;
        let stats = self
            .ui
            .update_frame(
                Rect {
                    size: self.size,
                    ..Default::default()
                },
                frame,
            )
            .unwrap();
        self.deadline = stats.next_deadline;
        let transaction = self
            .extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap();
        syna::host::Frame { transaction, stats }
    }
}

#[test]
fn avatars_loop_independently_and_restart_on_selection() {
    let mut chat = Chat::new(8);
    chat.resize(Size {
        width: 640.,
        height: 760.,
    });
    let mut sample = |millis, action| {
        if let Some(action) = action {
            chat.action(action);
        }
        chat.frame(Duration::from_millis(millis));
        let image = syna::render::cpu_frame(chat.extractor.scene(), 640, 760);
        let pixels = image.data_as_u8_slice();
        // Locate each tile by its painted left edge, away from the initial.
        chat.list
            .rows()
            .take(2)
            .map(|(_, entity)| {
                let avatar = chat.ui.world.get::<MessageRow>(entity).unwrap().avatar.root;
                let top = chat.ui.layout.geometry(avatar).unwrap().0.y.round() as usize;
                (0..36)
                    .find(|offset| pixels[((top + offset) * 640 + 23) * 4 + 1] > 100)
                    .unwrap()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(sample(0, None), [0, 0]);
    assert_eq!(sample(90, None), [9, 0]);
    assert_eq!(sample(180, None), [12, 9]);
    assert_eq!(sample(540, None), [6, 4]);
    assert_eq!(sample(1000, Some(ListAction::Next)), [0, 0]);
    assert_eq!(sample(1180, None), [0, 12]);
    assert_eq!(sample(1380, None), [12, 1]);
    assert_eq!(sample(2000, None), [0, 0]);
    assert_eq!(sample(2440, None)[1], 12);
    assert!(chat.deadline.is_some());
}
