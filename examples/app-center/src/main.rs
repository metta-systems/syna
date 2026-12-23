mod model;
mod screens;

use {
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
    ui: Ui,
    tree: Tree,
    art: Rc<Art>,
    installer: Installer,
    search: Search,
    extractor: Extractor,
    pending: Option<(Duration, Request<Entry>, Entry)>,
    fail_once: bool,
    rebuild: bool,
    smoke: Option<usize>,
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
            ui,
            art,
            search: Search::default(),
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
            1 if self.tree.entity("open-firefox").is_some()
                && self.tree.entity("results").is_some() =>
            {
                ("open-firefox", vec![enter])
            }
            2 if self.tree.entity("retry").is_some() => ("retry", vec![enter]),
            3 if self.tree.entity("details").is_some() => ("back", vec![enter]),
            4 if self.tree.entity("search").is_some() => {
                assert_eq!(self.tree.field("search").unwrap().editor().text(), "fir");
                assert_eq!(self.ui.input().focus(), self.tree.entity("open-firefox"));
                println!("App Center native replay passed");
                host.close();
                return;
            }
            _ => return,
        };
        let entity = self.tree.entity(target).unwrap();
        if !self
            .ui
            .change_focus(|input, world| input.focus_entity(world, entity))
        {
            return;
        }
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
            && providers.read(world, app_details(id)) == AsyncValue::Loading
            && let Some(entry) = providers
                .read(world, catalog())
                .into_iter()
                .find(|entry| entry.id == id)
        {
            let deadline =
                host.now + Duration::from_millis(if self.smoke.is_some() { 15 } else { 300 });
            self.pending = Some((deadline, providers.begin(world, app_details(id)), entry));
            host.request_frame_at(deadline);
        }
    }
}

impl Handler<(), HostContext<'_>> for AppCenter {
    fn handle(&mut self, (): (), _: &mut HostContext) {}
}

impl Application for AppCenter {
    type Message = ();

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
        self.rebuild |= self.tree.event(&mut self.ui, event, host);
    }

    fn frame(&mut self, host: &mut HostContext) -> Frame {
        self.mock_backend(host);
        self.tree.frame(
            &mut self.ui,
            &mut self.extractor,
            host,
            core::mem::take(&mut self.rebuild),
            || Widget::consumer(Store(self.art.clone())),
        )
    }
}

/// Explore an in-memory application catalog.
#[derive(argh::FromArgs)]
struct Options {
    /// simulate an offline first request to exercise retry
    #[argh(switch)]
    fail_once: bool,
    /// replay search, failure, retry and Back on the native host, then close
    #[argh(switch)]
    smoke: bool,
}

fn main() -> Result<(), String> {
    let options: Options = argh::from_env();
    let mut app = AppCenter::new(options.fail_once || options.smoke);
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
            .replace("= Search apps", "= Buscar aplicaciones")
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
        assert!(window.app.tree.entity("open-firefox").is_none());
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
            labels.contains(&"Search apps")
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
        focus(&mut window, "open-firefox");
        assert_eq!(
            window.app.ui.input().focus(),
            window.app.tree.entity("open-firefox")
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
        press(&mut window, tab, None, now, &mut clipboard);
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
            window.app.tree.entity("open-firefox")
        );
    }
}

#[cfg(test)]
mod checks;
