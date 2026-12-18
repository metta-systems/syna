use alloc::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};
use core::time::Duration;
use syna::{
    animation::{Easing, Frame, Timing, Transition},
    core::Bitmap,
    extract::Extractor,
    prelude::*,
    scene::Transaction,
    text::Text,
};

mod editing;
#[cfg(feature = "headless")]
mod headless;
pub mod menu;
use editing::height;
use menu::{Menu, MessageCommand};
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
fn fonts() -> Text {
    let data: [Arc<[u8]>; 4] = [
        dejavu::sans::regular().into(),
        include_bytes!("../../markdown-window/fonts/NotoSansTamil.ttf")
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
    avatar: Entity,
    title: Entity,
    body: Entity,
    start: Duration,
}
impl Component for MessageRow {}
fn avatar_progress(frame: &mut Frame, start: Duration, key: u64) -> f32 {
    const MOTION: Duration = Duration::from_millis(720);
    let period = MOTION + Duration::from_millis(480 + 60 * (key % 5));
    // Derive the cycle from elapsed time so missed frames never shift the beat.
    let elapsed = frame.now.saturating_sub(start);
    let phase = Duration::from_nanos((elapsed.as_nanos() % period.as_nanos()) as u64);
    let cycle = if frame.now < start {
        start
    } else if phase >= MOTION {
        frame.now + (period - phase)
    } else {
        frame.now - phase
    };
    let mut track = Transition::settled(0.);
    track.retarget(
        cycle,
        1.,
        Timing {
            duration: MOTION,
            easing: Easing::Linear,
            ..Default::default()
        },
    );
    frame.sample(&mut track)
}

fn photo_height(width: f32) -> f32 {
    ((width - 90.) * 96. / 360.).clamp(64., 220.)
}
fn mount(
    ui: &mut Ui,
    key: u64,
    images: &[Bitmap; 2],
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
    let avatar = rail.child(
        ui,
        Flex {
            align: Align::Center,
            justify: Justify::Center,
            ..Default::default()
        },
    );
    item(ui, avatar.0, FlexItem::fixed(36.));
    fill(ui, avatar.0, accent);
    label(ui, avatar, &sender[..1], 18., 0x142232ff);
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

        ui.world
            .set(photo.0, PaintStyle::BITMAP, images[index].clone())
            .unwrap();
        photo.0
    });
    ui.world
        .insert(
            row.0,
            MessageRow {
                key,
                photo,
                avatar: avatar.0,
                title,
                body,
                start: now + Duration::from_millis(90 * (key % 4)),
            },
        )
        .unwrap();
    row
}

pub struct Chat {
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
    language: usize,
    catalogs: [Option<Arc<syna::l10n::Catalog>>; LANGUAGES.len()],
    pub menu: Option<Menu>,
    pending_menu: Option<(u64, [f32; 2])>,
    selection: Signal<Option<u64>>,
    saved: BTreeSet<u64>,
    activated: Option<u64>,
    images: [Bitmap; 2],
    measure: Text,
}
impl Chat {
    fn install_catalog(&mut self) {
        let (locale, ftl) = LANGUAGES[self.language];
        let catalog = self.catalogs[self.language].get_or_insert_with(|| {
            Arc::new(
                syna::l10n::Catalog::new(locale, ftl, include!("../locales/keys.rs"))
                    .expect("chat catalog"),
            )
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
        self.language = (self.language + 1) % LANGUAGES.len();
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
        fill(&mut ui, header.0, 0x0b1320ff);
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
        let mut chat = Self {
            ui,
            bridge: Default::default(),
            list,
            extractor: Extractor::default(),
            deadline: None,
            size: Size::default(),
            count,
            overrides: BTreeMap::new(),
            session: None,
            edit_serial: 0,
            clipboard: Box::<editing::SystemClipboard>::default(),
            summary,
            root: root.0,
            language: 0,
            catalogs: Default::default(),
            menu: None,
            pending_menu: None,
            selection,
            saved: BTreeSet::new(),
            activated: None,
            images: [
                super::landscape::postcard(false),
                super::landscape::postcard(true),
            ],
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
        let width = (size.width - 90.).max(1.);
        let heights =
            MESSAGES.map(|(_, text, _)| self.measure.paragraph(text, 16., 1., width).size.height);
        let overrides = &self.overrides;
        let row_height = |key: u64| {
            let text_height = match overrides.get(&key) {
                Some(text) => self.measure.paragraph(text, 16., 1., width).size.height,
                None => heights[key as usize % heights.len()],
            };
            height(key, size.width, text_height)
        };
        let mut row_height = row_height;
        self.list.resize(viewport, &mut row_height);
        if self.size == Size::default() {
            self.list
                .replace((0..self.count as u64).map(|key| (key, row_height(key))));
        }
        self.size = size;
        self.refresh_edit(false);
    }
    pub fn window_focus(&mut self, focused: bool, at: Duration) {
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
        let selection = self.selection;
        let previous = self.ui.world.signal_value(selection).copied().flatten();
        self.ui
            .world
            .set_signal(selection, self.list.selected())
            .unwrap();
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
                    session
                        .view
                        .present(&mut self.ui, LabelHandle(label), &session.editor);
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
                row.start = now;
                self.ui.world.insert(entity, row).unwrap();
            }
            let progress = avatar_progress(&mut frame, row.start, key);
            // Two arcs with a smaller second hop. Keep the tile inside its rail.
            let phase = (progress * 2.).fract();
            let bounce = 4. * phase * (1. - phase);
            let travel = if progress < 0.5 { 12. } else { 6. };
            self.ui
                .world
                .set(row.avatar, PaintStyle::OFFSET, [0., travel * bounce])
                .unwrap();
            self.ui
                .world
                .set(row.avatar, PaintStyle::OPACITY, 1. - 0.35 * bounce)
                .unwrap();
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
        self.extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap()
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
                let avatar = chat.ui.world.get::<MessageRow>(entity).unwrap().avatar;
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
