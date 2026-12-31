use {
    super::*,
    syna::host::{MemoryClipboard, Viewport, Window},
};

struct Replay {
    window: Window<AppCenter>,
    now: Duration,
    size: Size,
}

impl Replay {
    fn new(width: f32, height: f32) -> Self {
        let mut replay = Self {
            window: Window::new(AppCenter::new(false), || {}),
            now: Duration::ZERO,
            size: Size { width, height },
        };
        replay.resize(width, height);
        replay
    }

    fn resize(&mut self, width: f32, height: f32) {
        self.size = Size { width, height };
        self.window.event(
            Event::Viewport(Viewport {
                size: self.size,
                scale: 1.,
            }),
            self.now,
            &mut MemoryClipboard::default(),
        );
        self.advance(1)
    }

    fn advance(&mut self, millis: u64) {
        self.now += Duration::from_millis(millis);
        self.window.frame(self.now, &mut MemoryClipboard::default());
    }

    fn click(&mut self, key: &str) {
        let app = &mut self.window.app;
        let entity = app
            .tree
            .entity(key)
            .unwrap_or_else(|| panic!("missing {key}"));
        assert!(app.tree.activate(&mut app.ui, entity), "{key}");
        app.rebuild = true;
        self.advance(1)
    }

    fn capture(&self, page: &str) {
        let app = &self.window.app;
        let mut access = syna::a11y::Window::default();
        app.semantics(&mut access);
        assert!(access.nodes.len() > 5, "{page}");
        self.capture_image(page);
    }

    fn capture_image(&self, page: &str) {
        let app = &self.window.app;
        if let Some(dir) = std::env::var_os("SYNA_CAPTURE") {
            let pixels = syna::render::cpu_frame(
                app.extractor.scene(),
                self.size.width as u16,
                self.size.height as u16,
            );
            std::fs::write(
                std::path::PathBuf::from(dir).join(format!("{page}-{}.png", self.size.width)),
                pixels.into_png().unwrap(),
            )
            .unwrap();
        }
    }
}

#[test]
fn screens() {
    for (width, height) in [(1330., 850.), (500., 620.)] {
        let mut replay = Replay::new(width, height);
        replay.advance(300);
        replay.capture("explore");
        replay.click("open-snap-libreoffice");
        replay.advance(320);
        replay.capture("details");
        replay.click("back");
        replay.advance(210);
        replay.click("tab-Manage");
        replay.advance(300);
        replay.capture("manage");
    }
}

impl Replay {
    fn entity(&self, key: &str) -> syna::Entity {
        self.window
            .app
            .tree
            .entity(key)
            .unwrap_or_else(|| panic!("missing {key}"))
    }

    fn focus(&mut self, key: &str) {
        let target = self.entity(key);
        assert!(
            self.window
                .app
                .ui
                .change_focus(|input, world| input.focus_entity(world, target))
        );
    }

    fn event(&mut self, event: Event) {
        self.window
            .event(event, self.now, &mut MemoryClipboard::default());
        self.advance(1);
    }

    fn state<T: Clone + 'static>(&mut self, provider: syna_providers::Provider<T>) -> T {
        let app = &mut self.window.app;
        app.tree.providers().read(&mut app.ui.world, provider)
    }

    fn scroll(&mut self, key: &str, distance: f64) {
        assert!(self.window.app.tree.scroll_by(key, distance));
        self.window.app.rebuild = true;
        self.advance(1);
    }
}

#[test]
fn retained_routes_exclude_hidden_actions_and_restore_scrolled_focus() {
    use syna::{a11y, host::Scroll};
    let mut replay = Replay::new(1100., 580.);
    replay.scroll("explore-Explore", 215.);
    let field = replay.entity("search");
    let card = replay.entity("open-snap-libreoffice");
    replay.focus("open-snap-libreoffice");
    let mut access = a11y::Window::default();
    replay.window.app.semantics(&mut access);
    let id = access.id(card, a11y::ROOT).unwrap();
    assert_eq!(access.nodes[&id].position, Some(1));
    let click = || {
        access
            .request(&replay.window.app.ui.world, id, a11y::Action::Click, None)
            .unwrap()
    };
    let stale = click();
    let open = click();
    let before = replay.window.app.ui.world.traversal().preorder().len();
    replay.event(Event::Access(open));
    assert!(replay.window.app.tree.transitioning());
    assert_eq!(replay.window.app.tree.depth(), 2);
    replay.window.app.semantics(&mut access);
    assert!(!access.nodes.contains_key(&id));
    replay.event(Event::Access(stale));
    replay.advance(330);
    assert_eq!(replay.window.app.tree.depth(), 2);
    assert!(!replay.window.app.tree.transitioning());
    assert!(replay.window.app.ui.world.contains(field));
    let retained = replay.window.app.ui.world.traversal().preorder().len();
    let back = replay.entity("back");
    replay.event(Event::Scroll(Scroll::Pixels([-80., 0.])));
    assert_eq!(replay.window.app.tree.offset("gallery"), Some(80.));
    assert_eq!(replay.window.app.tree.offset("details"), Some(0.));
    replay.event(Event::Scroll(Scroll::Pixels([0., -50.])));
    assert_eq!(replay.window.app.tree.offset("details"), Some(50.));
    replay.click("channel");
    assert_eq!(
        replay.state(channel(Package::Snap("libreoffice".into()))),
        1
    );
    replay.click("back");
    assert!(replay.window.app.tree.transitioning());
    assert_eq!(replay.entity("search"), field);
    assert_eq!(replay.entity("open-snap-libreoffice"), card);
    assert_eq!(replay.window.app.ui.input().focus(), Some(card));
    assert_eq!(replay.window.app.tree.offset("explore-Explore"), Some(215.));
    replay.advance(210);
    assert!(!replay.window.app.ui.world.contains(back));
    let after = replay.window.app.ui.world.traversal().preorder().len();
    println!("live ECS owners before {before} with Details {retained} after {after}");
    assert_eq!(before, after);
}

#[test]
fn manage_filters_and_mutations_follow_package_identity() {
    let mut replay = Replay::new(1240., 820.);
    replay.window.app.ui.reduced_motion = true;
    replay.click("tab-Manage");
    let row = replay.entity("open-deb-libreoffice");
    replay.focus("open-deb-libreoffice");
    replay.click("open-deb-libreoffice");
    replay.advance(350);
    assert!(!replay.window.app.tree.transitioning());
    replay.click("back");
    assert_eq!(replay.window.app.ui.input().focus(), Some(row));
    assert_eq!(replay.state(section()), Section::Manage);
    replay.click("format");
    replay.click("choice-1");
    assert!(
        replay
            .state(results())
            .iter()
            .all(|entry| entry.format() == "Snap")
    );
    replay.click("format");
    replay.click("choice-2");
    replay.click("system");
    replay.click("sort");
    replay.click("choice-1");
    assert!(
        replay
            .state(results())
            .iter()
            .all(|entry| entry.format() == "Deb")
    );
    replay.click("remove-deb-libreoffice");
    replay.advance(130);
    assert_eq!(
        replay.state(job()),
        Job::Running(Operation::Remove(Package::Deb("libreoffice".into())), 20)
    );
    replay.click("remove-deb-libreoffice");
    assert_eq!(replay.state(job()), Job::Idle);
    replay.window.app.installer.fail_once = true;
    for attempt in 0..2 {
        replay.click("remove-deb-libreoffice");
        for _ in 0..5 {
            replay.advance(130)
        }
        if attempt == 0 {
            assert_eq!(
                replay.state(job()),
                Job::Failed(Operation::Remove(Package::Deb("libreoffice".into())))
            )
        }
    }
    assert!(
        replay
            .window
            .app
            .tree
            .entity("open-deb-libreoffice")
            .is_none()
    );
    replay.click("check");
    replay.click("update-all");
    for _ in 0..5 {
        replay.advance(130)
    }
    assert!(!replay.state(updates()));
    replay.click("tab-Explore");
    replay.click("open-snap-libreoffice");
    replay.advance(350);
    replay.click("install");
    for _ in 0..5 {
        replay.advance(130)
    }
    replay.click("back");
    let entries = replay.state(catalog());
    assert!(
        entries
            .iter()
            .find(|entry| entry.id == Package::Snap("libreoffice".into()))
            .unwrap()
            .installed
    );
    assert!(
        !entries
            .iter()
            .find(|entry| entry.id == Package::Deb("libreoffice".into()))
            .unwrap()
            .installed
    );
}

#[test]
fn resize_preserves_leading_tile_and_pointer_activates_whole_card() {
    use syna::{PointerButton, PointerChange};
    let mut replay = Replay::new(1200., 570.);
    replay.scroll("explore-Explore", 454.);
    let music = replay.entity("open-snap-music");
    replay.resize(510., 620.);
    assert_eq!(replay.entity("open-snap-music"), music);
    let bounds = replay.window.app.ui.accessible_bounds(music).unwrap();
    assert!(bounds.size.width > 350.);
    let position = [bounds.x + 20., bounds.y + 36.];
    for change in [
        PointerChange::Down(PointerButton::Primary),
        PointerChange::Up(PointerButton::Primary),
    ] {
        replay.event(Event::Pointer {
            id: 0,
            kind: Default::default(),
            position,
            change,
            modifiers: Default::default(),
        })
    }
    assert_eq!(
        replay.state(selected()),
        Some(Package::Snap("music".into()))
    );
    replay.advance(350);
    replay.click("back");
    replay.advance(190);
    assert_eq!(replay.entity("open-snap-music"), music);
    assert_eq!(replay.window.app.ui.input().focus(), Some(music));
}

#[test]
fn late_search_result_cannot_replace_the_latest_query() {
    let mut replay = Replay::new(1100., 620.);
    replay.focus("search");
    replay.event(Event::Commit("l".into()));
    assert_eq!(replay.state(search_request()), AsyncValue::Loading);
    replay.event(Event::Commit("ibre".into()));
    replay.advance(55);
    let latest = replay.state(results());
    assert_eq!(latest.len(), 2);
    assert_ne!(latest[0].id, latest[1].id);
    assert_eq!(
        replay.state(search_request()),
        AsyncValue::Data(latest.clone())
    );
    let first = replay.entity("open-snap-libreoffice");
    replay.advance(160);
    assert_eq!(replay.state(search_request()), AsyncValue::Data(latest));
    assert_eq!(replay.entity("open-snap-libreoffice"), first);
    replay.click("tab-Manage");
    assert_eq!(
        replay
            .window
            .app
            .tree
            .field("search")
            .unwrap()
            .editor()
            .text(),
        ""
    );
}

#[test]
fn back_reveals_the_focused_card_after_a_covered_grid_changes_columns() {
    let mut replay = Replay::new(1200., 810.);
    replay.focus("open-snap-terminal");
    let card = replay.entity("open-snap-terminal");
    replay.click("open-snap-terminal");
    replay.advance(320);
    replay.resize(500., 430.);
    replay.click("back");
    replay.advance(210);
    assert_eq!(replay.entity("open-snap-terminal"), card);
    assert_eq!(replay.window.app.ui.input().focus(), Some(card));
    assert!(replay.window.app.tree.offset("explore-Explore").unwrap() > 0.);
}

#[test]
fn manage_filters_reflow_without_replacing_the_search_field() {
    let mut replay = Replay::new(1200., 720.);
    replay.click("tab-Manage");
    let field = replay.entity("installed-search");
    for width in [1200., 460., 1200.] {
        replay.resize(width, 720.);
        assert_eq!(replay.entity("installed-search"), field);
        let bounds = |key| {
            replay
                .window
                .app
                .ui
                .accessible_bounds(replay.entity(key))
                .unwrap()
        };
        let search = bounds("installed-search");
        let format = bounds("format");
        let system = bounds("system");
        assert!((format.size.height - 37.).abs() < 0.01);
        assert!(system.x + system.size.width <= width);
        if width == 460. {
            assert!(
                format.y >= search.y + search.size.height,
                "{format:?} {search:?}"
            );
        } else {
            assert!(
                format.x >= search.x + search.size.width,
                "{format:?} {search:?}"
            );
        }
    }
}

#[test]
fn featured_banner_keeps_its_action_across_local_layout_changes() {
    let mut replay = Replay::new(1200., 720.);
    let discover = replay.entity("discover");
    for width in [460., 1200.] {
        replay.resize(width, 720.);
        assert_eq!(replay.entity("discover"), discover);
        let bounds = replay.window.app.ui.accessible_bounds(discover).unwrap();
        assert!(bounds.size.width > 0. && bounds.x >= 0. && bounds.x + bounds.size.width <= width);
    }
    replay.click("discover");
    assert_eq!(replay.state(section()), Section::Featured);
}

#[test]
fn gallery_keeps_writer_and_impress_at_their_original_aspect_ratios() {
    let mut replay = Replay::new(1100., 920.);
    replay.click("open-snap-libreoffice");
    replay.advance(330);
    for (key, ratio) in [("preview-0", 1024. / 768.), ("preview-2", 1024. / 720.)] {
        if key == "preview-2" {
            replay.scroll("gallery", 1600.);
        }
        let preview = replay.entity(key);
        let ui = &replay.window.app.ui;
        let image = ui.world.children(preview).next().unwrap();
        let tile = ui.layout.allocated_slot(preview).unwrap();
        let fitted = ui.input().placement(image).unwrap().bounds;
        assert!((fitted.size.width / fitted.size.height - ratio).abs() < 0.001);
        assert!((tile.size.width - fitted.size.width).abs() < 0.01);
        assert!((fitted.y - tile.y - (tile.size.height - fitted.size.height) / 2.).abs() < 0.01);
    }
}

#[test]
fn details_header_clips_scrolling_actions_and_gallery_supports_drag_keys_and_access() {
    use syna::{
        PointerButton, PointerChange, a11y,
        host::{Key, NamedKey},
    };
    let mut replay = Replay::new(1100., 580.);
    replay.scroll("explore-Explore", 215.);
    replay.click("open-snap-libreoffice");
    replay.advance(330);
    replay.advance(200);
    let title = replay.entity("details-title");
    let bounds = |replay: &Replay, owner| replay.window.app.ui.accessible_bounds(owner).unwrap();
    let expanded = bounds(&replay, title);
    assert_eq!(expanded.size.height, 108.);
    replay.scroll("details", 85.);
    assert_eq!(title, replay.entity("details-title"));
    let collapsed = bounds(&replay, title);
    assert_eq!(collapsed.y, expanded.y);
    assert_eq!(collapsed.size.height, 54.);
    let action = replay.entity("channel");
    let clipped = bounds(&replay, action);
    assert!(clipped.y >= collapsed.y + 54.);
    assert!(
        !replay
            .window
            .app
            .ui
            .input()
            .contains_point(action, [clipped.x + 10., collapsed.y + 50.])
    );
    let gallery = replay.entity("gallery");
    let slot = bounds(&replay, gallery);
    let position = [slot.x + 540., slot.y + 90.];
    for (change, distance) in [
        (PointerChange::Down(PointerButton::Primary), 0.),
        (PointerChange::Move, 400.),
        (PointerChange::Up(PointerButton::Primary), 400.),
    ] {
        replay.event(Event::Pointer {
            id: 0,
            kind: Default::default(),
            position: [position[0] - distance, position[1]],
            change,
            modifiers: Default::default(),
        });
    }
    assert_eq!(replay.window.app.ui.input().focus(), Some(gallery));
    assert_eq!(replay.window.app.tree.offset("details"), Some(85.));
    replay.advance(200);
    assert_eq!(replay.window.app.tree.offset("gallery"), Some(660.));
    let calc = replay.entity("preview-1");
    assert_eq!(bounds(&replay, calc).size.width, 648.);
    replay.resize(950., 580.);
    assert_eq!(replay.entity("preview-1"), calc);
    let mut access = a11y::Window::default();
    replay.window.app.semantics(&mut access);
    let selected = access.id(gallery, a11y::NodeId(2)).unwrap();
    assert_eq!(access.focus(), selected);
    assert_eq!(access.nodes[&selected].label.as_deref(), Some("Calc"));
    assert_eq!(access.nodes[&selected].position, Some(1));
    assert_eq!(access.nodes[&selected].total, Some(3));
    assert_eq!(access.nodes[&selected].bounds, Some(bounds(&replay, calc)));
    replay.window.app.ui.reduced_motion = true;
    replay.event(Event::Key {
        key: Key::Named(NamedKey::ArrowRight),
        text: None,
        pressed: true,
        repeat: false,
        modifiers: Default::default(),
    });
    replay.window.app.semantics(&mut access);
    assert_eq!(access.focus(), access.id(gallery, a11y::NodeId(3)).unwrap());
    let request = access
        .request(
            &replay.window.app.ui.world,
            selected,
            a11y::Action::Click,
            None,
        )
        .unwrap();
    replay.event(Event::Access(request));
    replay.window.app.semantics(&mut access);
    assert_eq!(access.focus(), selected);
    let next = replay.entity("slide-2");
    let neighbor = bounds(&replay, next);
    for change in [
        PointerChange::Down(PointerButton::Primary),
        PointerChange::Up(PointerButton::Primary),
    ] {
        replay.event(Event::Pointer {
            id: 0,
            kind: Default::default(),
            position: [neighbor.x + neighbor.size.width / 2., neighbor.y + 20.],
            change,
            modifiers: Default::default(),
        });
    }
    replay.window.app.semantics(&mut access);
    assert_eq!(access.focus(), access.id(gallery, a11y::NodeId(3)).unwrap());
}

#[test]
#[ignore = "CPU sampling, run in release mode"]
fn profile_specialized_layouts() {
    use std::time::Instant;
    let mut replay = Replay::new(1100., 580.);
    replay.scroll("explore-Explore", 215.);
    replay.click("open-snap-libreoffice");
    replay.advance(330);
    for (name, step, count) in [
        ("flow", 0., 160),
        ("header", 1., 240),
        ("gallery", 10., 240),
    ] {
        let mut samples = Vec::new();
        for index in 0..count {
            let start = Instant::now();
            if step > 0. {
                replay.window.app.tree.scroll_by(
                    if name == "header" {
                        "details"
                    } else {
                        "gallery"
                    },
                    if index % 120 < 60 { step } else { -step },
                );
                replay.window.app.rebuild = true;
            }
            replay.now += Duration::from_millis(1);
            let frame = replay
                .window
                .frame(replay.now, &mut MemoryClipboard::default());
            samples.push(start.elapsed());
            if step == 0. {
                assert_eq!((frame.stats.measured, frame.stats.arranged), (0, 0));
            }
        }
        samples.sort_unstable();
        println!(
            "{name} p50 {:?} p95 {:?}",
            samples[count / 2],
            samples[count * 95 / 100]
        );
    }
}

#[test]
fn install_progress_refreshes_the_button_without_rebuilding_details() {
    let mut replay = Replay::new(1100., 920.);
    replay.click("open-snap-libreoffice");
    replay.advance(330);
    replay.window.app.rebuild = true;
    replay.advance(200);
    let button = replay.entity("install");
    let gallery = replay.entity("gallery");
    replay.focus("install");
    let app = &mut replay.window.app;
    let full = app.tree.stats().descriptions;
    app.tree.providers().set(
        &mut app.ui.world,
        job(),
        Job::Running(Operation::Install(Package::Snap("libreoffice".into())), 20),
    );
    replay.advance(1);
    let app = &replay.window.app;
    assert_eq!(app.tree.entity("install"), Some(button));
    assert_eq!(app.tree.entity("gallery"), Some(gallery));
    assert_eq!(app.ui.input().focus(), Some(button));
    assert!(app.ui.semantics(button).unwrap().name.contains("20"));
    let partial = app.tree.stats().descriptions;
    assert!(partial > 0 && partial < full, "{partial} vs {full}");
    println!("full {full} descriptions, progress {partial}");
}

#[test]
fn catalog_icons_are_local_fallbacks_for_installed_theme_resources() {
    let root = std::env::temp_dir().join(format!("app-center-icons-{}", std::process::id()));
    let actions = root.join("icons/Yaru/32x32/actions");
    std::fs::create_dir_all(&actions).unwrap();
    let icon = bundled_icon("edit-find-symbolic").unwrap();
    std::fs::write(actions.join("document-open.png"), icon).unwrap();
    std::fs::write(actions.join("music-app.png"), icon).unwrap();
    std::fs::write(actions.join("games-app.png"), b"broken").unwrap();
    let resources = syna_yaru::Resources::from_roots([root.clone()]);
    let installed = resources.icons();
    assert!(installed.lookup("app-center").is_none());
    assert!(installed.lookup("../actions/document-open").is_none());
    assert_eq!(installed.lookup("document-open").unwrap().width, 32);
    let icons = resources.icons_with_fallback(bundled_icon);
    assert_eq!(icons.lookup("music-app").unwrap().width, 32);
    assert_eq!(icons.lookup("games-app").unwrap().width, 96);
    assert!(icons.lookup("unknown").is_none());
    for entry in fixtures() {
        assert!(bundled_icon(entry.icon).is_some(), "{}", entry.icon);
    }
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn secondary_routes_restore_focus_and_ignore_covered_actions() {
    use syna::host::{Key, Modifiers, NamedKey};
    let mut replay = Replay::new(500., 620.);
    replay.window.app.ui.reduced_motion = true;
    replay.click("tab-Addons");
    for key in ["drivers", "media"] {
        replay.focus(key);
        let covered = replay.entity(key);
        replay.click(key);
        assert_eq!(replay.window.app.tree.depth(), 2);
        let app = &mut replay.window.app;
        assert!(!app.tree.activate(&mut app.ui, covered));
        assert_eq!(app.ui.input().focus(), app.tree.entity("back"));
        replay.event(Event::Key {
            key: Key::Named(NamedKey::ArrowLeft),
            modifiers: Modifiers {
                alt: true,
                ..Default::default()
            },
            pressed: true,
            repeat: false,
            text: None,
        });
        assert_eq!(replay.window.app.tree.depth(), 1);
        assert_eq!(replay.window.app.ui.input().focus(), Some(covered));
    }
    replay.click("tab-Games");
    replay.click("external");
    replay.click("back");
    assert_eq!(replay.state(section()), Section::Games);
}

#[test]
fn compact_and_wide_route_inventory() {
    for (width, height) in [(500., 620.), (1330., 850.)] {
        for (page, path) in [
            ("search", "/search?query=libre"),
            ("deb", "/deb?deb=libreoffice"),
            ("snap", "/snap?snap=firefox"),
            ("local", "/local-deb?local-deb=sample.deb"),
            ("tools", "/externalTools"),
            ("addons", "/addons"),
            ("drivers", "/additionalDrivers"),
            ("media", "/mediaSupport"),
            ("codecs", "/gstreamer?resources=Video%20decoder%7Ch264"),
        ] {
            let mut replay = Replay::new(width, height);
            replay
                .window
                .app
                .configure(Start::parse(path).unwrap(), false);
            replay.advance(1);
            replay.advance(350);
            replay.capture(page);
            match page {
                "search" => {
                    replay.entity("open-snap-libreoffice");
                    replay.entity("open-deb-libreoffice");
                }
                "addons" => {
                    replay.entity("media");
                }
                _ => {
                    if matches!(page, "snap" | "deb") {
                        replay.entity("details");
                    } else {
                        replay.entity("auxiliary");
                        let back = replay
                            .window
                            .app
                            .ui
                            .accessible_bounds(replay.entity("back"))
                            .unwrap();
                        assert!(
                            back.y >= 0. && back.y + back.size.height <= 44.,
                            "{page} {back:?}"
                        );
                        assert!(back.size.height >= 36., "{page} {back:?}");
                    }
                    replay.click("back");
                    replay.entity("search");
                }
            }
        }
    }
}

#[test]
fn unsupported_codec_and_invalid_file_have_recoverable_states() {
    let mut replay = Replay::new(500., 620.);
    assert!(Start::parse("/local-deb").is_err());
    assert!(Start::parse("/unregistered").is_err());
    for (path, key) in [
        ("/local-deb?local-deb=bad.deb", "retry-inspection"),
        ("/gstreamer?resources=Foo%7Cunsupported", "empty"),
    ] {
        replay
            .window
            .app
            .configure(Start::parse(path).unwrap(), false);
        replay.advance(1);
        replay.entity(key);
        replay.click("back");
        replay.entity("search");
    }
}

#[test]
fn retry_keeps_the_working_source_and_rejects_late_catalog_replies() {
    // Connect in mock mode, then inject replies through the real window mailbox.
    let mut replay = Replay::new(1330., 850.);
    replay
        .window
        .app
        .configure(Start::parse("/search?query=libre").unwrap(), true);
    replay.advance(250);
    let send = replay.window.messenger();
    let entries: Vec<_> = fixtures()
        .into_iter()
        .filter(|e| e.name == "LibreOffice")
        .collect();
    assert_eq!(entries.len(), 2);
    send.send(Reply::Catalog(
        1,
        entries[..1].to_vec(),
        "Deb unavailable".into(),
    ))
    .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    replay.entity("open-snap-libreoffice");
    replay.click("retry-catalog");
    replay.advance(250);
    send.send(Reply::Catalog(2, entries, String::new()))
        .unwrap();
    send.send(Reply::Catalog(1, vec![], "Late error".into()))
        .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    assert!(replay.state(notice()).is_empty());
    replay.entity("open-deb-libreoffice");
    replay.click("open-snap-libreoffice");
    replay.entity("details");
    replay.click("back");
    assert_eq!(replay.state(query()), "libre");
}

#[test]
fn deep_links_keep_search_context_and_repeated_codec_parameters() {
    let start = Start::parse("/snap?snap=firefox&query=web+browser&category=productivity").unwrap();
    assert_eq!(start.package, Some(Package::Snap("firefox".into())));
    assert_eq!(start.query, "web browser");
    assert_eq!(start.section, Some(Section::Productivity));
    let codecs =
        Start::parse("/gstreamer?resources=A%7Cone&resources=invalid&resources=B%7Ctwo%7Cextra")
            .unwrap();
    assert_eq!(
        codecs.page,
        Some(Page::Codecs(vec![
            ("A".into(), "one".into()),
            ("B".into(), "two".into())
        ]))
    );
    assert!(Start::parse("/snap?snap=--help").is_err());
    assert!(Start::parse("/deb?deb=..%2Fetc").is_err());
}

#[test]
fn featured_apps_move_between_banner_and_compact_grid() {
    let mut replay = Replay::new(1330., 850.);
    replay.window.app.configure(Start::default(), true);
    replay.advance(1);
    let entries = fixtures()
        .into_iter()
        .filter(|e| matches!(e.id, Package::Snap(_)))
        .take(9)
        .collect();
    replay
        .window
        .messenger()
        .send(Reply::Catalog(1, entries, String::new()))
        .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    replay.entity("banner-snap-firefox");
    assert!(replay.window.app.tree.entity("open-snap-firefox").is_none());
    replay.click("banner-snap-firefox");
    replay.entity("details");
    replay.click("back");
    replay.resize(500., 620.);
    replay.entity("open-snap-firefox");
    assert!(
        replay
            .window
            .app
            .tree
            .entity("banner-snap-firefox")
            .is_none()
    );
}

#[test]
fn clear_search_restores_catalog_and_focus() {
    let mut replay = Replay::new(500., 620.);
    replay.focus("search");
    replay.event(Event::Commit("libre".into()));
    replay.advance(100);
    replay.click("clear-search");
    assert_eq!(replay.state(query()), "");
    assert_eq!(
        replay
            .window
            .app
            .tree
            .field("search")
            .unwrap()
            .editor()
            .text(),
        ""
    );
    assert_eq!(
        replay.window.app.ui.input().focus(),
        Some(replay.entity("search"))
    );
    replay.entity("open-snap-firefox");
}

#[test]
fn prefetched_tabs_open_in_one_frame_and_preserve_their_catalog() {
    let mut replay = Replay::new(1330., 850.);
    replay.window.app.configure(Start::default(), true);
    replay.advance(1);
    let send = replay.window.messenger();
    for section in [Section::Explore, Section::Games, Section::Development] {
        let mut item = fixtures().remove(0);
        item.category = section;
        send.send(Reply::Tab(section, vec![item], String::new()))
            .unwrap();
    }
    let mut installed = fixtures().remove(0);
    installed.installed = true;
    send.send(Reply::Updates(Offers {
        versions: [(installed.id.clone(), "2.0".into())].into(),
        errors: vec![],
    }))
    .unwrap();
    send.send(Reply::Tab(Section::Manage, vec![installed], String::new()))
        .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    replay.entity("manage-badge");
    for tab in [
        Section::Games,
        Section::Development,
        Section::Games,
        Section::Explore,
    ] {
        replay.click(&format!("tab-{tab:?}"));
        let AsyncValue::Data(items) = replay.state(search_request()) else {
            panic!("tab did not use cached data")
        };
        assert_eq!(items[0].category, tab);
        assert!(replay.window.deadline().is_some());
        let target = match tab {
            Section::Explore => "discover",
            Section::Games => "featured-game",
            _ => "open-snap-firefox",
        };
        let position = |r: &Replay| {
            r.window
                .app
                .ui
                .accessible_bounds(r.entity(target))
                .unwrap()
                .y
        };
        let start = position(&replay);
        replay.advance(140);
        let middle = position(&replay);
        replay.advance(160);
        assert!(
            start > middle && middle > position(&replay),
            "{tab:?} did not slide up"
        );
    }
    send.send(Reply::Updates(Offers::default())).unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    assert!(replay.window.app.tree.entity("manage-badge").is_none());
}

#[test]
#[cfg(target_os = "linux")]
fn window_buttons_send_native_requests() {
    use syna::host::WindowAction;
    let mut replay = Replay::new(500., 620.);
    assert!(replay.window.app.client_decorations());
    replay.click("window-minimize");
    assert_eq!(
        replay.window.requests.window_action.take(),
        Some(WindowAction::Minimize)
    );
    replay.click("window-maximize");
    assert_eq!(
        replay.window.requests.window_action.take(),
        Some(WindowAction::ToggleMaximize)
    );
    replay.window.requests.maximized = true;
    replay.advance(1);
    replay.click("window-restore");
    assert_eq!(
        replay.window.requests.window_action.take(),
        Some(WindowAction::ToggleMaximize)
    );
    replay.click("window-close");
    assert!(replay.window.closing());
}

#[test]
fn manage_groups_updates_by_package_and_aligns_the_toolbar() {
    let mut replay = Replay::new(1330., 882.);
    replay.window.app.configure(Start::default(), true);
    replay.advance(1);
    let send = replay.window.messenger();
    let mut snap = fixtures().remove(0);
    snap.installed = true;
    snap.name = "alpha".into();
    snap.id = Package::Snap("same".into());
    let mut deb = snap.clone();
    deb.name = "Beta".into();
    deb.id = Package::Deb("same".into());
    send.send(Reply::Tab(
        Section::Manage,
        vec![deb.clone(), snap.clone()],
        String::new(),
    ))
    .unwrap();
    send.send(Reply::Updates(Offers {
        versions: [
            (deb.id, "3.0".into()),
            (snap.id, "2.0".into()),
            (Package::Deb("absent".into()), "4.0".into()),
        ]
        .into(),
        errors: vec![],
    }))
    .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    replay.click("tab-Manage");
    replay.advance(320);
    let rows = replay.state(pending_updates());
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].target, "2.0");
    assert_eq!(rows[1].target, "3.0");
    assert!(replay.state(results()).is_empty());
    let bounds = |key| {
        replay
            .window
            .app
            .ui
            .accessible_bounds(replay.entity(key))
            .unwrap()
    };
    let check = bounds("check");
    let all = bounds("update-all");
    let first = bounds("update-snap-same");
    let second = bounds("update-deb-same");
    assert_eq!(check.y, all.y);
    assert_eq!(all.x - check.x - check.size.width, 10.);
    assert_eq!(second.y - first.y, 56.);
    assert_eq!(first.x, second.x);
    assert_eq!(all.x + all.size.width - first.x - first.size.width, 16.);
    replay.capture("updates");
    replay.resize(500., 620.);
    replay.capture("updates");
    replay.click("update-snap-same");
    assert_eq!(replay.state(job()), Job::Idle);
    let mut tx = replay.state(transaction()).unwrap();
    assert_eq!(
        tx.change,
        Change::Refresh(vec![Package::Snap("same".into())])
    );
    assert_eq!(tx.stage, Stage::Prepare);
    // Stand in for the Linux worker without connecting to a package daemon.
    let set_stage = |replay: &mut Replay, stage| {
        let app = &mut replay.window.app;
        app.tree.providers().set(
            &mut app.ui.world,
            transaction(),
            Some(Transaction {
                change: Change::Refresh(vec![Package::Snap("same".into())]),
                stage,
            }),
        );
        replay.advance(1);
    };
    set_stage(&mut replay, Stage::Preparing);
    let plan = vec!["Snap · same".to_owned()];
    send.send(Reply::Transaction(Stage::Review(plan.clone())))
        .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(320);
    // The compact review can have just five nodes with native decorations.
    let mut access = syna::a11y::Window::default();
    replay.window.app.semantics(&mut access);
    use syna::a11y::{Action, Role};
    assert!(access.nodes.values().any(|node| {
        node.role == Role::Label && node.value.as_deref() == Some(plan[0].as_str())
    }));
    for name in ["Cancel", "Update"] {
        assert!(
            access.nodes.values().any(|node| {
                node.role == Role::Button
                    && node.label.as_deref() == Some(name)
                    && !node.disabled
                    && node.actions.contains(&Action::Click)
            }),
            "missing review action {name}"
        );
    }
    replay.capture_image("review");
    replay.click("confirm-change");
    tx = replay.state(transaction()).unwrap();
    assert_eq!(tx.stage, Stage::Apply(plan));
    set_stage(&mut replay, Stage::Running("1/3".into()));
    replay.click("cancel-change");
    send.send(Reply::Transaction(Stage::Running("2/3".into())))
        .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    assert_eq!(
        replay.state(transaction()).unwrap().stage,
        Stage::Cancelling
    );
    send.send(Reply::Transaction(Stage::Failed("Cancelled".into())))
        .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    replay.click("retry-change");
    assert_eq!(replay.state(transaction()).unwrap().stage, Stage::Prepare);
    replay.click("cancel-change");
    assert!(replay.state(transaction()).is_none());
}

#[test]
fn installed_sort_uses_bytes_and_keeps_unknown_dates_last() {
    let mut entries = fixtures();
    entries.truncate(3);
    for (entry, (date, bytes)) in entries.iter_mut().zip([
        (Some(12), 360_000),
        (None, 1_300_000_000),
        (Some(7), 950_000),
    ]) {
        entry.updated_at = date;
        entry.installed_bytes = Some(bytes);
    }
    InstalledOrder::Newest.sort(&mut entries);
    assert_eq!(entries[0].updated_at, Some(12));
    assert_eq!(entries[2].updated_at, None);
    InstalledOrder::Oldest.sort(&mut entries);
    assert_eq!(entries[0].updated_at, Some(7));
    assert_eq!(entries[2].updated_at, None);
    InstalledOrder::Smallest.sort(&mut entries);
    assert_eq!(entries[0].size_label(), "360 kB");
    InstalledOrder::Largest.sort(&mut entries);
    assert_eq!(entries[0].size_label(), "1 GB");
}

#[test]
fn installed_filters_keep_the_sort_button_on_the_desktop_toolbar() {
    let mut replay = Replay::new(1330., 850.);
    replay.click("tab-Manage");
    replay.advance(320);
    let bounds = |key| {
        replay
            .window
            .app
            .ui
            .accessible_bounds(replay.entity(key))
            .unwrap()
    };
    let sort = bounds("sort");
    let format = bounds("format");
    assert!((sort.y - format.y).abs() < 1.);
    assert!(sort.x + sort.size.width <= 1194.);
    replay.click("sort");
    replay.click("choice-5");
    assert!(replay.state(filters()).installed_order == InstalledOrder::Largest);
    assert!(replay.window.app.tree.entity("choice-5").is_none());
}

#[test]
fn smoke_reaches_back_with_mock_services() {
    let mut replay = Replay::new(1330., 850.);
    replay.window.app.fail_once = true;
    replay.window.app.smoke = Some(0);
    for frame in 1..=16 {
        replay.advance(350);
        replay.event(Event::Presented(frame));
        if replay.window.closing() {
            return;
        }
    }
    panic!("Smoke stalled at {:?}", replay.window.app.smoke);
}

#[test]
fn external_changes_reconcile_search_details_and_manage_per_source() {
    let mut replay = Replay::new(1330., 850.);
    replay
        .window
        .app
        .configure(Start::parse("/search?query=libre").unwrap(), true);
    replay.advance(250);
    let send = replay.window.messenger();
    let mut entries: Vec<_> = fixtures()
        .into_iter()
        .filter(|e| e.name == "LibreOffice")
        .collect();
    for entry in &mut entries {
        entry.installed = false;
    }
    let mut installed = entries
        .iter()
        .find(|e| matches!(e.id, Package::Snap(_)))
        .unwrap()
        .clone();
    installed.installed = true;
    installed.version = "2".into();
    let dispatch = |replay: &mut Replay, msg| {
        send.send(msg).unwrap();
        replay
            .window
            .dispatch(replay.now, &mut MemoryClipboard::default());
        replay.advance(1);
    };
    dispatch(&mut replay, Reply::Catalog(1, entries, String::new()));
    replay.click("open-snap-libreoffice");
    dispatch(
        &mut replay,
        Reply::Inventory(vec![installed.clone()], String::new()),
    );
    let details = app_details(installed.id.clone());
    assert!(
        matches!(replay.state(app_details(installed.id.clone())),AsyncValue::Data(e) if e.installed && e.version=="2")
    );
    assert_eq!(
        replay
            .state(results())
            .iter()
            .filter(|e| e.installed)
            .count(),
        1
    );
    dispatch(
        &mut replay,
        Reply::Inventory(vec![], "Snap unavailable".into()),
    );
    assert_eq!(replay.state(inventory()), [installed]);
    dispatch(&mut replay, Reply::Inventory(vec![], String::new()));
    assert!(matches!(replay.state(details),AsyncValue::Data(e) if !e.installed));
    assert!(replay.state(inventory()).is_empty());
    assert!(replay.state(results()).iter().all(|e| !e.installed));
    dispatch(&mut replay, Reply::Product(999, Box::default()));
    assert!(replay.state(product()).is_none());
}

#[test]
fn games_cycle_and_rank_only_after_an_explicit_request() {
    for section in BUNDLES {
        let start = Start::parse(&format!("/search?category={}", section.slug())).unwrap();
        assert_eq!(start.section, Some(*section));
    }
    let mut replay = Replay::new(1330., 850.);
    replay
        .window
        .app
        .configure(Start::parse("/search?category=games").unwrap(), true);
    replay.advance(1);
    let send = replay.window.messenger();
    let games = fixtures()
        .into_iter()
        .filter(|e| e.format() == "Snap")
        .take(2)
        .collect();
    send.send(Reply::Tab(Section::Games, games, String::new()))
        .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(320);
    replay.capture("games");
    assert!(!replay.state(request_chart()));
    replay.click("next-game");
    assert_eq!(replay.state(spotlight()), 1);
    replay.click("previous-game");
    assert_eq!(replay.state(spotlight()), 0);
    replay.click("game-ratings");
    assert!(replay.state(request_chart()));
    let mut outside = fixtures().remove(0);
    outside.id = Package::Snap("outside".into());
    send.send(Reply::Chart(Ok(vec![outside]))).unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    replay.entity("games-snap-outside");
    replay.resize(500., 620.);
    replay.capture("games");
}

#[test]
fn desktop_invocations_preserve_resources_and_distinguish_urls_from_files() {
    use argh::FromArgs;
    let parse = |args: &[&str]| Options::from_args(&["app-center"], args).unwrap().start();
    for args in [
        &["--snap", "vlc"][..],
        &["snap://vlc"],
        &["vlc"],
        &["--unified-details", "vlc"],
    ] {
        assert_eq!(
            parse(args).unwrap().package,
            Some(Package::Snap("vlc".into()))
        );
    }
    assert_eq!(
        parse(&["--search", "music & video"]).unwrap().query,
        "music & video"
    );
    assert_eq!(
        parse(&["--updates"]).unwrap().section,
        Some(Section::Manage)
    );
    assert_eq!(
        parse(&["appcenter://addons/media-support/"]).unwrap().page,
        Some(Page::Media)
    );
    assert_eq!(
        parse(&["./my app.deb"]).unwrap().page,
        Some(Page::Local("./my app.deb".into()))
    );
    assert_eq!(
        parse(&["--gst", "audio|aac,mp4", "--gst", "movie|h+264"])
            .unwrap()
            .page,
        Some(Page::Codecs(vec![
            ("audio".into(), "aac,mp4".into()),
            ("movie".into(), "h+264".into())
        ]))
    );
    assert!(parse(&["snap://foo&query=bar"]).is_err());
    assert!(parse(&["--updates", "--smoke"]).is_err());
}

#[test]
fn live_search_preserves_relevance_and_can_sort_by_download_size() {
    let mut replay = Replay::new(500., 620.);
    replay
        .window
        .app
        .configure(Start::parse("/search?query=app").unwrap(), true);
    replay.advance(250);
    let send = replay.window.messenger();
    let mut entries = fixtures();
    entries.truncate(3);
    for (entry, mb) in entries.iter_mut().zip([25, 100, 2]) {
        entry.size = mb;
    }
    send.send(Reply::Catalog(1, entries.clone(), String::new()))
        .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    assert_eq!(replay.state(results()), entries);
    replay.click("sort");
    replay.click("search-choice-4");
    let sizes = replay
        .state(results())
        .iter()
        .map(|e| e.size)
        .collect::<Vec<_>>();
    assert_eq!(sizes, [100, 25, 2]);
    replay.click("format");
    replay.click("search-choice-1");
    assert!(
        replay
            .state(results())
            .iter()
            .all(|e| matches!(e.id, Package::Snap(_)))
    );
}

#[test]
fn guest_bundle_only_reviews_missing_snaps() {
    let mut replay = Replay::new(1330., 850.);
    let section = Section::Category("game-dev");
    replay.window.app.configure(
        Start {
            section: Some(section),
            ..Default::default()
        },
        true,
    );
    replay.advance(1);
    let mut game = fixtures().remove(0);
    game.id = Package::Snap("godot".into());
    game.installed = false;
    let mut installed = game.clone();
    installed.id = Package::Snap("blender".into());
    installed.installed = true;
    let mut deb = game.clone();
    deb.id = Package::Deb("godot".into());
    let send = replay.window.messenger();
    send.send(Reply::Catalog(
        1,
        vec![deb, installed, game.clone()],
        String::new(),
    ))
    .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(320);
    replay.click("install-bundle");
    assert_eq!(
        replay.state(transaction()).unwrap(),
        Transaction {
            change: Change::InstallBundle(vec![game.id]),
            stage: Stage::Prepare
        }
    );
}

#[cfg(target_os = "linux")]
#[test]
fn desktop_activation_waits_for_review_and_restores_the_existing_window() {
    let mut replay = Replay::new(1100., 720.);
    replay.advance(320);
    replay.click("open-snap-libreoffice");
    replay.advance(320);
    let send = replay.window.messenger();
    let tx = Transaction {
        change: Change::Install(Package::Snap("libreoffice".into()), None),
        stage: Stage::Review(vec!["Snap · libreoffice".into()]),
    };
    let app = &mut replay.window.app;
    app.tree
        .providers()
        .set(&mut app.ui.world, transaction(), Some(tx.clone()));
    send.send(Reply::Activate(Some(Start::parse("/manage").unwrap())))
        .unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    assert_eq!(
        replay.window.requests.window_action.take(),
        Some(syna::host::WindowAction::Present)
    );
    replay.advance(1);
    assert_eq!(replay.state(transaction()), Some(tx));
    assert_ne!(replay.state(section()), Section::Manage);
    let app = &mut replay.window.app;
    app.tree
        .providers()
        .set(&mut app.ui.world, transaction(), None);
    replay.advance(1);
    replay.advance(320);
    replay.advance(1);
    assert_eq!(replay.window.app.tree.depth(), 1);
    assert_eq!(replay.state(section()), Section::Manage);
    assert!(replay.state(selected()).is_none());
    send.send(Reply::Activate(None)).unwrap();
    replay
        .window
        .dispatch(replay.now, &mut MemoryClipboard::default());
    replay.advance(1);
    assert_eq!(replay.state(section()), Section::Manage);
}

#[cfg(target_os = "linux")]
#[test]
fn ubuntu_wheel_step_preserves_precision_scrolling() {
    use syna::host::Scroll;
    let mut replay = Replay::new(1100., 580.);
    replay.event(Event::Scroll(Scroll::Lines([0., -1.])));
    assert_eq!(replay.window.app.tree.offset("explore-Explore"), Some(53.));
    replay.event(Event::Scroll(Scroll::Pixels([0., -2.5])));
    assert_eq!(replay.window.app.tree.offset("explore-Explore"), Some(55.5));
}
