mod backend;
#[cfg(target_os = "linux")]
mod desktop;
#[cfg(target_os = "linux")]
mod linux;
mod model;
#[cfg(target_os = "linux")]
mod ratings;
mod screens;
#[cfg(target_os = "linux")]
mod transactions;

use {
    backend::{Backend, Reply},
    core::time::Duration,
    model::*,
    screens::*,
    std::rc::Rc,
    syna::{
        Background, PaintStyle, Size, Ui,
        extract::Extractor,
        host::{Application, Event, Frame, HostContext},
        messaging::Handler,
    },
    syna_flutters::{Tree, Widget},
    syna_providers::{AsyncValue, Request},
};

fn bundled_icon(name: &str) -> Option<&'static [u8]> {
    include!(concat!(env!("OUT_DIR"), "/icons.rs"))
}

struct AppCenter {
    #[cfg(target_os = "linux")]
    desktop: Option<desktop::Desktop>,
    activation: Option<Start>,
    ui: Ui,
    tree: Tree,
    art: Rc<Art>,
    backend: Backend,
    installer: Installer,
    search: Search,
    extractor: Extractor,
    pending: Option<(Duration, Request<Entry>, Entry)>,
    fail_once: bool,
    rebuild: bool,
    smoke: Option<usize>,
    title_press: Option<(Duration, [f32; 2])>,
}

impl AppCenter {
    fn new(fail_once: bool) -> Self {
        let mut ui = Ui::default();
        let resources = if cfg!(test) {
            syna_yaru::Resources::default()
        } else {
            syna_yaru::Resources::installed()
        };
        let colors = resources.install_theme(&mut ui, dejavu::sans::regular().into());
        let icons = resources.icons_with_fallback(bundled_icon);
        let gallery = [
            include_bytes!("../assets/writer.png").as_slice(),
            include_bytes!("../assets/calc.png"),
            include_bytes!("../assets/impress.png"),
        ]
        .map(|bytes| syna::assets::decode_png(bytes).unwrap())
        .into();
        let art = Rc::new(Art {
            icons,
            gallery,
            colors,
        });
        let root = ui.column();
        ui.world
            .set(
                root.0,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color: art.colors.panel,
                },
            )
            .unwrap();
        let mut tree = Tree::navigator(&mut ui, root);
        tree.providers()
            .override_with(&mut ui.world, catalog(), fixtures());
        Self {
            #[cfg(target_os = "linux")]
            desktop: None,
            activation: None,
            ui,
            art,
            search: Search::default(),
            backend: Backend::default(),
            installer: Installer {
                fail_once,
                ..Default::default()
            },
            tree,
            extractor: Extractor::default(),
            pending: None,
            fail_once,
            rebuild: true,
            smoke: None,
            title_press: None,
        }
    }

    fn replay(&mut self, host: &mut HostContext) {
        use syna::host::{Key, NamedKey};
        let Some(step) = self.smoke else { return };
        if self.tree.transitioning() {
            return;
        }
        let enter = Key::Named(NamedKey::Enter);
        let (target, keys) = match step {
            0 => ("search", vec![Key::Character("fir".into())]),
            1 if self.tree.entity("open-snap-firefox").is_some()
                && self.tree.entity("results").is_some() =>
            {
                ("open-snap-firefox", vec![enter])
            }
            2 if self.tree.entity("retry").is_some() => ("retry", vec![enter]),
            3 if self.tree.entity("details").is_some() => ("back", vec![enter]),
            4 if self.tree.entity("search").is_some() => {
                assert_eq!(self.tree.field("search").unwrap().editor().text(), "fir");
                assert_eq!(
                    self.ui.input().focus(),
                    self.tree.entity("open-snap-firefox")
                );
                println!("App Center native replay passed");
                host.close();
                return;
            }
            _ => return,
        };
        let entity = self.tree.entity(target).unwrap();
        if self.ui.input().focus() != Some(entity)
            && !self
                .ui
                .change_focus(|input, world| input.focus_entity(world, entity))
        {
            return;
        }
        println!("App Center replay · {target}");
        self.smoke = Some(step + 1);
        for key in keys {
            let text = if let Key::Character(value) = &key {
                Some(value.clone())
            } else {
                None
            };
            for pressed in [true, false] {
                self.event(
                    Event::Key {
                        key: key.clone(),
                        text: text.clone(),
                        pressed,
                        repeat: false,
                        modifiers: Default::default(),
                    },
                    host,
                );
            }
        }
    }

    fn activate_destination(&mut self, host: &mut HostContext) {
        if self.activation.is_none()
            || self.tree.transitioning()
            || self
                .tree
                .providers()
                .read(&mut self.ui.world, transaction())
                .is_some()
        {
            return;
        }
        if self.tree.depth() > 1 {
            if let Some(back) = self.tree.entity("back") {
                self.rebuild |= self.tree.activate(&mut self.ui, back);
                host.request_redraw();
            }
            return;
        }
        let start = self.activation.take().unwrap();
        let live_mode = self.tree.providers().read(&mut self.ui.world, live());
        self.backend.restart_lookup();
        self.configure(start, live_mode);
    }

    fn mock_backend(&mut self, host: &mut HostContext) {
        let providers = self.tree.providers();
        self.search.advance(providers, &mut self.ui.world, host);
        self.installer.advance(providers, &mut self.ui.world, host);
        let world = &mut self.ui.world;
        if let Some((deadline, _, _)) = &self.pending {
            if host.now < *deadline {
                return;
            }
            let (_, request, entry) = self.pending.take().unwrap();
            let result = if core::mem::take(&mut self.fail_once) {
                Err("offline".into())
            } else {
                Ok(entry)
            };
            providers.complete(world, request, result);
        }
        if let Some(id) = providers.read(world, selected())
            && providers.read(world, app_details(id.clone())) == AsyncValue::Loading
        {
            let Some(entry) = providers
                .read(world, catalog())
                .into_iter()
                .find(|entry| entry.id == id)
            else {
                providers.set(
                    world,
                    app_details(id),
                    AsyncValue::Error("Package unavailable".into()),
                );
                return;
            };
            let deadline =
                host.now + Duration::from_millis(if self.smoke.is_some() { 15 } else { 300 });
            self.pending = Some((deadline, providers.begin(world, app_details(id)), entry));
            host.request_frame_at(deadline);
        }
    }
}

impl Application for AppCenter {
    type Message = Reply;
    fn client_decorations(&self) -> bool {
        cfg!(target_os = "linux")
    }

    fn started(&mut self, address: syna::messaging::Messenger<Reply>, _: &mut HostContext) {
        #[cfg(target_os = "linux")]
        if let Some(desktop) = &self.desktop {
            self.activation = desktop.attach(address.clone());
        }
        self.connect(address)
    }

    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }

    fn semantics(&self, window: &mut syna::a11y::Window) {
        self.tree.semantics(&self.ui, window, "App Center")
    }

    fn event(&mut self, event: Event, host: &mut HostContext) {
        if self.smoke.is_some() && matches!(event, Event::Presented(_)) {
            self.replay(host);
            return;
        }
        if let Event::Focus(focused) = &event {
            if *focused && self.backend.lost_focus {
                let providers = self.tree.providers();
                if providers.read(&mut self.ui.world, live()) {
                    providers.set(&mut self.ui.world, check_updates(), true);
                    if let Some(page) = providers.read(&mut self.ui.world, direct())
                        && providers.read(&mut self.ui.world, transaction()).is_none()
                    {
                        providers.set(&mut self.ui.world, inspect(), Some(page));
                    }
                    host.request_redraw();
                }
            }
            self.backend.lost_focus = !focused;
        }
        if self.client_decorations()
            && let Event::Pointer {
                position,
                change: syna::PointerChange::Down(syna::PointerButton::Primary),
                ..
            } = &event
            && position[1] < 44.
            && position[0] < host.viewport.size.width - 112.
        {
            let on_control = ["search-box", "back"].iter().any(|key| {
                self.tree
                    .entity(key)
                    .and_then(|id| self.ui.accessible_bounds(id))
                    .is_some_and(|rect| {
                        position[0] >= rect.x && position[0] < rect.x + rect.size.width
                    })
            });
            if !on_control {
                let previous = self.title_press.replace((host.now, *position));
                if previous.is_some_and(|(time, [x, y])| {
                    host.now.saturating_sub(time) < Duration::from_millis(400)
                        && (x - position[0]).abs() < 5.
                        && (y - position[1]).abs() < 5.
                }) {
                    self.title_press = None;
                    host.window_action(syna::host::WindowAction::ToggleMaximize);
                } else {
                    host.window_action(syna::host::WindowAction::Drag);
                }
                return;
            }
        }
        if let Event::Key {
            key: syna::host::Key::Named(syna::host::NamedKey::ArrowLeft),
            modifiers,
            pressed: true,
            repeat: false,
            ..
        } = &event
            && modifiers.alt
            && let Some(back) = self.tree.entity("back")
        {
            self.rebuild |= self.tree.activate(&mut self.ui, back);
            host.request_redraw();
            return;
        }
        // The Ubuntu client advances 53 logical pixels per discrete wheel
        // step. Retain the native resolution of precision scrolling.
        let event = match event {
            Event::Scroll(syna::host::Scroll::Lines(lines)) if cfg!(target_os = "linux") => {
                Event::Scroll(syna::host::Scroll::Pixels(lines.map(|line| line * 53.)))
            }
            event => event,
        };
        self.rebuild |= self.tree.event(&mut self.ui, event, host);
    }

    fn frame(&mut self, host: &mut HostContext) -> Frame {
        let providers = self.tree.providers();
        let world = &mut self.ui.world;
        if providers.read(world, maximized()) != host.maximized() {
            providers.set(world, maximized(), host.maximized());
        }
        if let Some(action) = providers.read(world, title_button()) {
            providers.set(world, title_button(), None);
            match action {
                TitleButton::Minimize => host.window_action(syna::host::WindowAction::Minimize),
                TitleButton::Maximize => {
                    host.window_action(syna::host::WindowAction::ToggleMaximize)
                }
                TitleButton::Close => host.close(),
            }
        }
        self.activate_destination(host);
        self.service(host);
        let transitioning = self.tree.transitioning();
        let frame = self.tree.frame(
            &mut self.ui,
            &mut self.extractor,
            host,
            core::mem::take(&mut self.rebuild),
            || Widget::consumer(Store(self.art.clone())),
        );
        // A transition can finish in this frame after activation was deferred.
        if transitioning
            && self.activation.is_some()
            && !self.tree.transitioning()
            && self
                .tree
                .providers()
                .read(&mut self.ui.world, transaction())
                .is_none()
        {
            host.request_redraw();
        }
        frame
    }
}

/// Explore and manage Ubuntu applications.
#[derive(argh::FromArgs)]
struct Options {
    /// use the offline catalog
    #[argh(switch)]
    mock: bool,
    /// initial App Center route, including query parameters
    #[argh(option)]
    route: Option<String>,
    /// open a Snap by name
    #[argh(option)]
    snap: Option<String>,
    /// search for applications
    #[argh(option)]
    search: Option<String>,
    /// open Manage
    #[argh(switch)]
    updates: bool,
    /// open unified Snap and Deb details (already enabled)
    #[argh(switch)]
    unified_details: bool,
    /// pass a GStreamer resource description|id (repeatable)
    #[argh(option)]
    gst: Vec<String>,
    /// open a Snap name, snap:// or appcenter:// URL or local Debian package
    #[argh(positional)]
    path: Option<String>,
    /// simulate an offline first request to exercise retry
    #[argh(switch)]
    fail_once: bool,
    /// replay search, failure, retry and Back on the native host, then close
    #[argh(switch)]
    smoke: bool,
}

impl Options {
    fn start(&self) -> Result<Start, String> {
        let modes = [
            self.path.is_some(),
            self.route.is_some(),
            self.snap.is_some(),
            self.search.is_some(),
            self.updates,
            !self.gst.is_empty(),
            self.smoke,
        ];
        if modes.into_iter().filter(|v| *v).count() > 1 {
            return Err("Choose one App Center destination".into());
        }
        // Both package formats share Details, including when a desktop
        // launcher passes the upstream experimental switch.
        let _ = self.unified_details;
        if let Some(route) = &self.route {
            return Start::parse(route);
        }
        if self.updates {
            return Start::parse("/manage");
        }
        if let Some(term) = &self.search {
            return Ok(Start {
                query: term.clone(),
                ..Start::default()
            });
        }
        if !self.gst.is_empty() {
            let query = form_urlencoded::Serializer::new(String::new())
                .extend_pairs(self.gst.iter().map(|value| ("resources", value)))
                .finish();
            return Start::parse(&format!("/gstreamer?{query}"));
        }
        let name = if let Some(value) = &self.path {
            let lower = value.to_ascii_lowercase();
            if lower.starts_with("file:") {
                let uri = url::Url::parse(value).map_err(|e| e.to_string())?;
                let path = uri.to_file_path().map_err(|_| "Expected local Deb file")?;
                if path.extension().is_none_or(|ext| ext != "deb")
                    || uri.query().is_some()
                    || uri.fragment().is_some()
                {
                    return Err("Expected local Deb file".into());
                }
                return Ok(Start {
                    page: Some(Page::Local(
                        path.into_os_string()
                            .into_string()
                            .map_err(|_| "Invalid package path")?,
                    )),
                    ..Start::default()
                });
            }
            if let Some(url) = lower.strip_prefix("appcenter://") {
                let route = url
                    .split(['?', '#'])
                    .next()
                    .unwrap_or_default()
                    .trim_end_matches('/');
                return match route {
                    "addons/media-support" => Start::parse("/mediaSupport"),
                    "addons" => Start::parse("/addons"),
                    _ if route.starts_with("addons/") => Start::parse("/addons"),
                    _ => Err("Unknown App Center URL".into()),
                };
            }
            if let Some(name) = value.strip_prefix("snap://") {
                name
            } else if value.ends_with(".deb") || (value.contains('/') && !value.contains("://")) {
                return Ok(Start {
                    page: Some(Page::Local(value.clone())),
                    ..Default::default()
                });
            } else {
                value
            }
        } else if let Some(name) = &self.snap {
            name
        } else {
            return Ok(Start::default());
        };
        let query = form_urlencoded::Serializer::new(String::new())
            .append_pair("snap", name)
            .finish();
        Start::parse(&format!("/snap?{query}"))
    }
}

fn main() -> Result<(), String> {
    let options: Options = argh::from_env();
    let start = options.start()?;
    let use_live =
        cfg!(target_os = "linux") && !(options.mock || options.smoke || options.fail_once);
    #[cfg(target_os = "linux")]
    let desktop = if use_live && std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some() {
        match desktop::Desktop::register() {
            Ok(None) => return Ok(()),
            Ok(owner) => owner,
            Err(error) => {
                eprintln!("Desktop activation unavailable: {error}");
                None
            }
        }
    } else {
        None
    };
    let mut app = AppCenter::new(options.fail_once || options.smoke);
    #[cfg(target_os = "linux")]
    {
        app.desktop = desktop;
    }
    app.configure(start, use_live);
    app.smoke = options.smoke.then_some(0);
    syna_host_winit::run(
        app,
        #[allow(clippy::needless_update)] // live-inspector adds optional host fields
        syna_host_winit::Options {
            title: "App Center".into(),
            size: Size {
                width: 1330.,
                height: 850.,
            },
            minimum: Size {
                width: 440.,
                height: 390.,
            },
            ..Default::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        syna::host::{Key, MemoryClipboard, NamedKey, Viewport, Window},
    };

    #[test]
    fn catalog_override_reaches_field_and_empty_search() {
        let mut app = AppCenter::new(false);
        let source = include_str!("../locales/source.ftl")
            .replace("= Search for apps", "= Buscar aplicaciones")
            .replace("= No apps found", "= Sin resultados");
        let catalog =
            syna::l10n::Catalog::new("es", &source, include!("../locales/keys.rs")).unwrap();
        let root = app.ui.world.roots().next().unwrap();
        app.ui
            .world
            .set(root, syna::Localization::CATALOG, Some(catalog.into()))
            .unwrap();
        app.tree
            .providers()
            .override_with(&mut app.ui.world, query(), "missing".to_string());
        let mut window = Window::new(app, || {});
        let mut clipboard = MemoryClipboard::default();
        window.event(
            Event::Viewport(Viewport {
                size: Size {
                    width: 580.,
                    height: 420.,
                },
                scale: 1.,
            }),
            Duration::ZERO,
            &mut clipboard,
        );
        window.frame(Duration::ZERO, &mut clipboard);
        window.frame(Duration::from_millis(210), &mut clipboard);
        let mut access = syna::a11y::Window::default();
        window.app.semantics(&mut access);
        assert!(
            access
                .nodes
                .values()
                .any(|node| node.label.as_deref() == Some("Buscar aplicaciones"))
        );
        assert!(
            access
                .nodes
                .values()
                .any(|node| node.value.as_deref() == Some("Sin resultados"))
        );
        assert!(window.app.tree.entity("open-snap-firefox").is_none());
    }

    #[test]
    fn search_keyboard_retry_and_back() {
        let mut app = AppCenter::new(true);
        app.ui.reduced_motion = true;
        let mut window = Window::new(app, || {});
        let mut clipboard = MemoryClipboard::default();
        let mut now = Duration::ZERO;
        window.event(
            Event::Viewport(Viewport {
                size: Size {
                    width: 580.,
                    height: 420.,
                },
                scale: 1.,
            }),
            now,
            &mut clipboard,
        );
        assert!(window.frame(now, &mut clipboard).transaction.is_some());
        let pixels = syna::render::cpu_frame(window.app.extractor.scene(), 580, 420);
        assert!(
            pixels
                .data_as_u8_slice()
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .any(|pixel| pixel == [231, 231, 231, 255])
        );
        let mut access = syna::a11y::Window::default();
        window.app.semantics(&mut access);
        let labels = access
            .nodes
            .values()
            .filter_map(|node| node.label.as_deref())
            .collect::<Vec<_>>();
        assert!(
            labels.contains(&"Search for apps")
                && labels.contains(&"View details · \u{2068}Firefox\u{2069}"),
            "{labels:?}"
        );
        let press = |window: &mut Window<AppCenter>,
                     key: Key,
                     text: Option<&str>,
                     now,
                     clipboard: &mut MemoryClipboard| {
            for pressed in [true, false] {
                window.event(
                    Event::Key {
                        key: key.clone(),
                        text: text.map(String::from),
                        pressed,
                        repeat: false,
                        modifiers: Default::default(),
                    },
                    now,
                    clipboard,
                );
            }
            window.frame(now, clipboard);
        };
        let tab = Key::Named(NamedKey::Tab);
        let enter = Key::Named(NamedKey::Enter);
        let focus = |window: &mut Window<AppCenter>, key: &str| {
            let owner = window.app.tree.entity(key).unwrap();
            assert!(
                window
                    .app
                    .ui
                    .change_focus(|input, world| input.focus_entity(world, owner)),
                "{key}"
            );
        };
        focus(&mut window, "search");
        assert_eq!(
            window.app.ui.input().focus(),
            window.app.tree.entity("search")
        );
        for letter in ["f", "i", "r"] {
            press(
                &mut window,
                Key::Character(letter.into()),
                Some(letter),
                now,
                &mut clipboard,
            );
        }
        assert_eq!(
            window.app.tree.field("search").unwrap().editor().text(),
            "fir"
        );
        now += Duration::from_millis(200);
        window.frame(now, &mut clipboard);
        focus(&mut window, "open-snap-firefox");
        assert_eq!(
            window.app.ui.input().focus(),
            window.app.tree.entity("open-snap-firefox")
        );
        press(&mut window, enter.clone(), None, now, &mut clipboard);
        assert!(window.app.tree.entity("loading").is_some());
        assert_eq!(
            window.app.ui.input().focus(),
            window.app.tree.entity("back")
        );
        now += Duration::from_millis(310);
        window.frame(now, &mut clipboard);
        assert!(window.app.tree.entity("retry").is_some());
        #[cfg(target_os = "linux")]
        for key in ["window-minimize", "window-maximize", "window-close"] {
            press(&mut window, tab.clone(), None, now, &mut clipboard);
            assert_eq!(
                window.app.ui.input().focus(),
                window.app.tree.entity(key),
                "{key}"
            );
        }
        press(&mut window, tab, None, now, &mut clipboard);
        assert_eq!(
            window.app.ui.input().focus(),
            window.app.tree.entity("retry")
        );
        press(&mut window, enter.clone(), None, now, &mut clipboard);
        assert!(window.app.tree.entity("loading").is_some());
        now += Duration::from_millis(310);
        window.frame(now, &mut clipboard);
        assert!(window.app.tree.entity("details").is_some());
        press(&mut window, enter, None, now, &mut clipboard);
        assert_eq!(
            window.app.tree.field("search").unwrap().editor().text(),
            "fir"
        );
        assert_eq!(
            window.app.ui.input().focus(),
            window.app.tree.entity("open-snap-firefox")
        );
    }
}

#[cfg(test)]
mod checks;
