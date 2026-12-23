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
        assert!(access.nodes.len() > 5);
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
        replay.capture("explore");
        replay.click("open-libreoffice");
        replay.advance(320);
        replay.capture("details");
        replay.click("back");
        replay.advance(210);
        replay.click("tab-Manage");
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
    let card = replay.entity("open-libreoffice");
    replay.focus("open-libreoffice");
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
    assert_eq!(replay.state(channel("libreoffice")), 1);
    replay.click("back");
    assert!(replay.window.app.tree.transitioning());
    assert_eq!(replay.entity("search"), field);
    assert_eq!(replay.entity("open-libreoffice"), card);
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
    assert!(
        replay
            .state(results())
            .iter()
            .all(|entry| entry.format() == "Snap")
    );
    replay.click("format");
    replay.click("system");
    replay.click("sort");
    assert!(
        replay
            .state(results())
            .iter()
            .all(|entry| entry.format() == "Deb")
    );
    replay.click("remove-deb-libreoffice");
    replay.advance(130);
    assert_eq!(replay.state(job()), Job::Running("deb-libreoffice", 20));
    replay.click("remove-deb-libreoffice");
    assert_eq!(replay.state(job()), Job::Idle);
    replay.window.app.installer.fail_once = true;
    for attempt in 0..2 {
        replay.click("remove-deb-libreoffice");
        for _ in 0..5 {
            replay.advance(130)
        }
        if attempt == 0 {
            assert_eq!(replay.state(job()), Job::Failed("deb-libreoffice"))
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
    replay.click("open-libreoffice");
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
            .find(|entry| entry.id == "libreoffice")
            .unwrap()
            .installed
    );
    assert!(
        !entries
            .iter()
            .find(|entry| entry.id == "deb-libreoffice")
            .unwrap()
            .installed
    );
}

#[test]
fn resize_preserves_leading_tile_and_pointer_activates_whole_card() {
    use syna::{PointerButton, PointerChange};
    let mut replay = Replay::new(1200., 570.);
    replay.scroll("explore-Explore", 454.);
    let music = replay.entity("open-music");
    replay.resize(510., 620.);
    assert_eq!(replay.entity("open-music"), music);
    let bounds = replay.window.app.ui.accessible_bounds(music).unwrap();
    assert!(bounds.size.width > 350.);
    let position = [bounds.x + 20., bounds.y + 36.];
    for change in [
        PointerChange::Down(PointerButton::Primary),
        PointerChange::Up(PointerButton::Primary),
    ] {
        replay.event(Event::Pointer {
            position,
            change,
            modifiers: Default::default(),
        })
    }
    assert_eq!(replay.state(selected()), Some("music"));
    replay.advance(350);
    replay.click("back");
    replay.advance(190);
    assert_eq!(replay.entity("open-music"), music);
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
    let first = replay.entity("open-libreoffice");
    replay.advance(160);
    assert_eq!(replay.state(search_request()), AsyncValue::Data(latest));
    assert_eq!(replay.entity("open-libreoffice"), first);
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
    replay.focus("open-terminal");
    let card = replay.entity("open-terminal");
    replay.click("open-terminal");
    replay.advance(320);
    replay.resize(500., 430.);
    replay.click("back");
    replay.advance(210);
    assert_eq!(replay.entity("open-terminal"), card);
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
        assert_eq!(format.size.height, 36.);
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
    replay.click("open-libreoffice");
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
    replay.click("open-libreoffice");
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
    replay.click("open-libreoffice");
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
    replay.click("open-libreoffice");
    replay.advance(330);
    replay.window.app.rebuild = true;
    replay.advance(200);
    let button = replay.entity("install");
    let gallery = replay.entity("gallery");
    replay.focus("install");
    let app = &mut replay.window.app;
    let full = app.tree.stats().descriptions;
    app.tree
        .providers()
        .set(&mut app.ui.world, job(), Job::Running("libreoffice", 20));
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
