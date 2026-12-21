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

    fn state<T: Clone + 'static>(&mut self, provider: syna_riverpod::Provider<T>) -> T {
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
