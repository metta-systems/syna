use {
    super::*,
    syna::{
        edit::Edit,
        host::{Application, Event, HostContext, Key, NamedKey, Scroll},
        messaging::Handler,
    },
};

impl Chat {
    pub(super) fn pointer_event(&mut self, event: InputEvent) -> bool {
        let Input::Pointer {
            id,
            position,
            change,
            ..
        } = event.input
        else {
            return false;
        };
        if self.active_pointer.is_some_and(|active| active != id) {
            return false;
        }
        match change {
            PointerChange::Down(PointerButton::Primary) => self.active_pointer = Some(id),
            PointerChange::Up(PointerButton::Primary) | PointerChange::Cancel => {
                self.active_pointer = None
            }
            _ => {}
        }
        match change {
            PointerChange::Down(PointerButton::Secondary) => self.context_at(position),
            _ if self.menu.is_some() => self.menu_event(event),
            PointerChange::Cancel => {
                self.list.pointer_on(None, false);
                if let Some(session) = &mut self.session {
                    session.dragging = false;
                }
            }
            PointerChange::Move
                if self
                    .session
                    .as_ref()
                    .is_some_and(|session| session.dragging) =>
            {
                self.edit_pointer(position, None, false)
            }
            PointerChange::Down(PointerButton::Primary)
            | PointerChange::Up(PointerButton::Primary) => {
                let down = matches!(change, PointerChange::Down(_));
                if self.session.is_some() {
                    self.edit_pointer(position, Some(down), event.modifiers.shift)
                } else {
                    self.pointer(position[0], position[1], down)
                }
            }
            _ => return false,
        }
        true
    }
}

impl Handler<(), HostContext<'_>> for Chat {
    fn handle(&mut self, (): (), _: &mut HostContext<'_>) {}
}

impl Application for Chat {
    type Message = ();

    #[cfg(feature = "reload")]
    fn development(&self) -> Option<syna::host::Development<Self>> {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut dev = syna::host::Development::new(self.root, |chat: &mut Chat| &mut chat.ui);
        #[cfg(feature = "dev")]
        dev.rust(
            directory.join("src/chat/policy.rs"),
            policy::behavior::PATCH,
            checkpoint::save,
            checkpoint::restore,
        );
        dev.styles_with(directory.join("src/chat.scss"), |chat| {
            let header = chat.ui.world.parent(chat.summary).unwrap();
            let colors = Colors::resolve(&chat.ui.world, header);
            let style = syna::style::Style::resolve(
                &chat.ui.world,
                header,
                "chat-header",
                Default::default(),
            );
            chat.header_color = style
                .background
                .map_or(0x0b1320ff, |color| color.resolve(&colors));
            fill(
                &mut chat.ui,
                header,
                policy::behavior::panel(chat.header_color),
            );
            chat.ui
                .world
                .set(
                    chat.summary,
                    TextStyle::COLOR,
                    style
                        .color
                        .map_or(0xa7bad0ff, |color| color.resolve(&colors)),
                )
                .unwrap();
        });
        dev.catalogs(
            LANGUAGES.map(|(locale, _)| {
                let file = if locale == "en" { "source" } else { locale };
                (locale, directory.join(format!("locales/{file}.ftl")))
            }),
            include!("../../locales/keys.rs"),
            |chat, catalogs| {
                chat.catalogs = catalogs;
                chat.install_catalog();
            },
        );
        dev.image(directory.join("assets/postcard.png"), self.images[0]);
        Some(dev)
    }

    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }

    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn semantics(&self, window: &mut syna::a11y::Window) {
        let (title, providers) = self.providers();
        self.ui.accessibility(window, &title, providers);
    }

    fn event(&mut self, event: Event, host: &mut HostContext<'_>) {
        let editing = self.session.is_some() && self.menu.is_none();
        match event {
            Event::Viewport(viewport) => self.resize(viewport.size),
            Event::Focus(focused) => self.window_focus(focused, host.now),
            // Desktop input can arrive between the scripted edit and its presentation.
            _ if self.smoke.is_some() && !matches!(event, Event::Presented(_)) => return,
            Event::Key {
                key,
                text,
                modifiers,
                pressed: true,
                repeat,
            } => {
                if editing && key != Key::Named(NamedKey::F5) {
                    crate::edit_key(self, &key, text.as_deref(), modifiers)
                } else {
                    crate::key_pressed(self, &key, repeat, modifiers)
                }
            }
            Event::Preedit(text, range) if editing => self.compose(&text, range, false),
            Event::Commit(text) if editing => self.compose(&text, None, true),
            Event::CancelIme if editing => self.compose("", None, false),
            Event::Pointer {
                id,
                kind,
                position,
                change,
                modifiers,
            } => {
                if !self.pointer_event(InputEvent {
                    at: host.now,
                    modifiers,
                    input: Input::Pointer {
                        id,
                        kind,
                        position,
                        change,
                    },
                }) {
                    return;
                }
            }
            Event::Scroll(delta) => {
                let amount = match delta {
                    Scroll::Lines([_, lines]) => lines * 44.,
                    Scroll::Pixels([_, pixels]) => pixels,
                };
                self.action(ListAction::Scroll(-f64::from(amount)));
            }
            Event::Access(request) => self.dispatch_access(request),
            Event::Presented(epoch) => match self.smoke {
                Some(Smoke::Startup) => {
                    println!("Presented before input at {:?}", host.now);
                    self.action(ListAction::Last);
                    self.context_for(99_999);
                    self.smoke = Some(Smoke::Menu);
                }
                Some(Smoke::Presented(target)) if epoch >= target => {
                    assert_eq!(self.list.selected(), Some(99999));
                    assert_eq!(
                        self.session.as_ref().unwrap().field.editor().text(),
                        "Hello שלום مرحبا"
                    );
                    assert!(self.caret_bounds().is_some());
                    println!("Presented edited message");
                    host.close();
                }
                _ => return,
            },
            _ => return,
        }
        host.request_redraw();
    }

    fn frame(&mut self, host: &mut HostContext<'_>) -> syna::host::Frame {
        let frame = self.frame_at(host.now);
        match self.smoke {
            Some(Smoke::Menu) => {
                assert!(self.menu.is_some());
                self.run_command(Command::Custom(MessageCommand::Edit));
                self.edit(Command::SelectAll);
                self.edit(Command::Custom(Edit::Insert("Hello שלום مرحبا".into())));
                self.smoke = Some(Smoke::Edit);
                host.request_redraw();
            }
            Some(Smoke::Edit) => {
                self.smoke = Some(Smoke::Presented(
                    frame.transaction.as_ref().expect("edit transaction").epoch,
                ))
            }
            _ => {}
        }
        if core::mem::take(&mut self.title_changed) {
            host.set_title(self.window_title());
        }
        host.set_ime_area(
            (self.session.is_some() && self.menu.is_none())
                .then(|| self.caret_bounds().unwrap_or_default()),
        );
        frame
    }
}

#[cfg(test)]
#[test]
fn desktop_input_cannot_change_a_pending_smoke_edit() {
    use syna::host::{MemoryClipboard, Window};
    let mut chat = Chat::new(10);
    chat.resize(Size {
        width: 640.,
        height: 760.,
    });
    chat.begin_edit(0);
    chat.edit(Command::SelectAll);
    chat.smoke = Some(Smoke::Edit);
    let mut window = Window::new(chat, || {});
    let mut clipboard = MemoryClipboard::default();
    let text = |chat: &Chat| {
        chat.session
            .as_ref()
            .unwrap()
            .field
            .editor()
            .text()
            .to_owned()
    };
    let original = text(&window.app);
    window.event(Event::Commit("m".into()), Duration::ZERO, &mut clipboard);
    assert_eq!(text(&window.app), original);
    window.app.smoke = None;
    window.event(Event::Commit("m".into()), Duration::ZERO, &mut clipboard);
    assert_eq!(text(&window.app), "m");
}

#[cfg(test)]
#[test]
fn window_routes_scroll_edit_and_ime_and_schedules_animation() {
    use syna::host::{MemoryClipboard, Viewport, Window};
    let mut window = Window::new(Chat::new(100), || {});
    let mut clipboard = MemoryClipboard::default();
    let now = Duration::ZERO;
    window.event(
        Event::Viewport(Viewport {
            size: Size {
                width: 640.,
                height: 760.,
            },
            scale: 1.,
        }),
        now,
        &mut clipboard,
    );
    window.event(Event::Focus(true), now, &mut clipboard);
    assert!(window.frame(now, &mut clipboard).transaction.is_some());
    assert!(window.deadline().is_some());
    window.event(Event::Scroll(Scroll::Lines([0., -5.])), now, &mut clipboard);
    window.frame(now, &mut clipboard);
    assert!(window.app.list.offset() > 0.);
    window.event(
        Event::Key {
            key: Key::Named(NamedKey::F2),
            text: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        },
        now,
        &mut clipboard,
    );
    window.app.edit(Command::SelectAll);
    window.event(
        Event::Preedit("か".into(), Some((3, 3))),
        now,
        &mut clipboard,
    );
    window.event(Event::Commit("仮".into()), now, &mut clipboard);
    window.frame(now, &mut clipboard);
    assert_eq!(
        window.app.session.as_ref().unwrap().field.editor().text(),
        "仮"
    );
    assert!(matches!(window.requests.ime, Some(Some(_))));
}

#[cfg(all(test, feature = "reload"))]
#[test]
fn chat_reloads_header_and_title_while_editing() {
    let mut chat = Chat::new(100);
    chat.resize(Size {
        width: 640.,
        height: 760.,
    });
    chat.frame(Duration::ZERO);
    crate::key_pressed(
        &mut chat,
        &Key::Named(NamedKey::F2),
        false,
        Default::default(),
    );
    chat.edit(Command::SelectAll);
    chat.edit(Command::Custom(Edit::Insert("draft".into())));
    let mut dev = chat.development().unwrap();
    let mut snapshot = syna::host::reload::Snapshot::read(1, dev.paths());
    snapshot.files[0].1 = Ok("chat-header {color: #123456}".into());
    let keys: &[syna::l10n::Mapping<'_>] = include!("../../locales/keys.rs");
    let title = keys
        .iter()
        .find(|entry| entry.0 == "Field notes")
        .unwrap()
        .2;
    snapshot.files[1].1 = Ok(format!("{title} = Live chat").into());
    assert!(dev.apply_snapshot(&mut chat, snapshot));
    chat.frame(Duration::ZERO);
    assert_eq!(
        chat.ui
            .world
            .resolve(chat.summary, TextStyle::COLOR)
            .unwrap()
            .value,
        0x123456ff
    );
    assert!(chat.window_title().contains("Live chat"));
    assert_eq!(
        chat.session.as_ref().unwrap().field.editor().text(),
        "draft"
    );
}

#[cfg(all(test, feature = "reload"))]
#[test]
fn shared_image_reload_recycles_and_retires_after_both_fences() {
    use syna::{
        host::reload::{Outcome, Patches, Snapshot},
        render::Retirement,
        scene::Paint,
    };
    let size = Size {
        width: 480.,
        height: 1800.,
    };
    let mut chat = Chat::new(100);
    chat.ui.reduced_motion = true;
    chat.resize(size);
    chat.frame(Duration::ZERO);
    let mut dev = chat.development().unwrap();
    let image = chat.images[0];
    let mut snapshot = Snapshot::read(1, dev.paths());
    let file = snapshot.files.len() - 1;
    let original = snapshot.files[file].1.clone().unwrap();
    for (revision, bad) in [(1, Err("missing".into())), (2, Ok(vec![0xff, 0]))] {
        snapshot.revision = revision;
        snapshot.files[file].1 = bad;
        dev.apply_snapshot(&mut chat, snapshot.clone());
        chat.frame(Duration::ZERO);
        assert_eq!(
            chat.ui
                .world
                .resolve(chat.root, Patches::LATEST)
                .unwrap()
                .value
                .outcome,
            Outcome::Rejected
        );
        assert_eq!(image.revision(&chat.ui.world), 1);
    }
    snapshot.revision = 3;
    snapshot.files[file].1 = Ok(original);
    dev.apply_snapshot(&mut chat, snapshot);
    chat.frame(Duration::ZERO);
    assert_eq!(image.revision(&chat.ui.world), 1);
    assert_eq!(
        chat.ui
            .world
            .resolve(chat.root, Patches::LATEST)
            .unwrap()
            .value
            .outcome,
        Outcome::Applied
    );
    let mut frames = Retirement::default();
    let mut retired = 0;
    for step in 1..=16 {
        let old = Arc::downgrade(&image.bitmap(&chat.ui.world).unwrap().pixels);
        frames.submit(step, chat.extractor.scene().clone());
        let mut bitmap = crate::landscape::postcard(false);
        Arc::make_mut(&mut bitmap.pixels)[0] = step as u8;
        assert_eq!(image.replace(&mut chat.ui.world, bitmap).unwrap(), 1 + step);
        let frame = chat.frame_at(Duration::ZERO);
        assert_eq!((frame.stats.measured, frame.stats.arranged), (0, 0));
        let current = &image.bitmap(&chat.ui.world).unwrap().pixels;
        let users = chat
            .extractor
            .scene()
            .items()
            .into_iter()
            .filter(|item| {
                matches!(
                    &item.visual.paint,
                    Paint::Image { pixels, .. } if Arc::ptr_eq(current, pixels)
                )
            })
            .count();
        assert!(users >= 2);
        frames.gpu_done(step);
        assert_eq!(frames.retired().count(), 0);
        assert!(old.upgrade().is_some());
        frames.release(step);
        retired += frames.retired().count();
        assert!(
            old.upgrade().is_none(),
            "old bytes still retained on swap {step}"
        );
    }
    assert_eq!(retired, 16);
    let mut fresh = Chat::new(100);
    fresh.ui.reduced_motion = true;
    fresh.images[0]
        .replace(
            &mut fresh.ui.world,
            image.bitmap(&chat.ui.world).unwrap().clone(),
        )
        .unwrap();
    fresh.resize(size);
    fresh.frame(Duration::ZERO);
    for scroll in [0., 3000.] {
        for app in [&mut chat, &mut fresh] {
            app.action(ListAction::Scroll(scroll));
            app.frame(Duration::ZERO);
        }
        let pixels = |app: &Chat| syna::render::cpu_frame(app.extractor.scene(), 480, 1800);
        assert!(pixels(&chat).data_as_u8_slice() == pixels(&fresh).data_as_u8_slice());
    }
}
