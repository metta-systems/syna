//! A local A2UI producer. UI construction and message handling live in Syna.
use {
    core::time::Duration,
    serde_json::{Value, json},
    syna::{
        extract::Extractor,
        host::{Application, Event, Frame, HostContext},
        messaging::Handler,
        prelude::*,
        text::Text,
    },
    syna_a2ui::{Catalog, Dispatch, Surface, Type},
};

#[path = "search_catalog.rs"]
mod catalog;
use catalog::APPS;

struct Search {
    smoke: bool,
    ui: Ui,
    surface: Surface,
    extractor: Extractor,
    #[cfg(test)]
    submissions: Vec<Value>,
    results: Vec<Value>,
    batch: Option<Duration>,
}

impl Search {
    fn new() -> Self {
        let mut ui = Ui::default();
        ui.layout.set_text(
            Text::new([dejavu::sans::regular().into()], 2 * 1024 * 1024).unwrap(),
            1.,
        );
        let parent = ui.container(Flex {
            padding: Insets::all(24.),
            ..Default::default()
        });
        ui.world
            .bind(
                parent.0,
                syna::core::PaintStyle::BACKGROUND,
                move |context| {
                    Ok(syna::core::Background {
                        bounds: None,
                        color: context.property(parent.0, Theme::SURFACE)?,
                    })
                },
            )
            .unwrap();
        ui.world
            .bind(parent.0, syna::core::TextStyle::COLOR, move |context| {
                context.property(parent.0, Theme::TEXT)
            })
            .unwrap();
        let mut catalog = Catalog::default();
        catalog.event("search", &[("query", Type::Text)]);
        catalog.function("details", &[("id", Type::Text)]);
        let initial = crate::description::initial();
        let mut surface = Surface::new(parent, catalog);
        surface.receive(&mut ui, &initial).unwrap();
        Self {
            smoke: false,
            ui,
            surface,
            extractor: Extractor::default(),
            #[cfg(test)]
            submissions: vec![],
            results: vec![],
            batch: None,
        }
    }

    fn send(&mut self, path: &str, value: Value) {
        let message = json!({"version":"1.0","updateDataModel":{"surfaceId":"search","path":path,"value":value}});
        self.surface
            .receive(&mut self.ui, &message.to_string())
            .unwrap()
    }

    fn respond(&mut self, dispatch: Dispatch, host: &mut HostContext) {
        match dispatch {
            Dispatch::Producer(message) => {
                #[cfg(test)]
                self.submissions.push(message["action"]["context"].clone());
                let query = message["action"]["context"]["query"]
                    .as_str()
                    .unwrap()
                    .trim()
                    .to_lowercase();
                self.results = APPS
                    .iter()
                    .filter(|(_, name, description)| {
                        format!("{name} {description}")
                            .to_lowercase()
                            .contains(&query)
                    })
                    .map(|(id, name, _)| json!({"id":id,"name":name}))
                    .collect();
                self.send("/detail", json!(""));
                self.send(
                    "/results",
                    json!(self.results.iter().take(1).collect::<Vec<_>>()),
                );
                self.send("/status", json!("Searching…"));
                self.batch = Some(host.now + Duration::from_millis(350));
            }
            Dispatch::Local { name, args } if name == "details" => {
                if let Some((_, title, description)) =
                    APPS.iter().find(|(id, _, _)| args["id"] == *id)
                {
                    self.send("/detail", json!(format!("{title} — {description}")));
                }
            }
            _ => {}
        }
        host.request_redraw()
    }
}

impl Handler<(), HostContext<'_>> for Search {
    fn handle(&mut self, _message: (), _host: &mut HostContext) {}
}

impl Application for Search {
    type Message = ();

    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }

    fn semantics(&self, window: &mut syna::a11y::Window) {
        self.ui.accessibility(
            window,
            "Find an app",
            self.surface.screen().providers(&self.ui),
        );
    }

    fn event(&mut self, event: Event, host: &mut HostContext) {
        if self.smoke && matches!(event, Event::Presented(_)) {
            host.close();
            return;
        }
        match self.surface.event(&mut self.ui, event, host) {
            Ok(Some(action)) => self.respond(action, host),
            Ok(None) => {}
            Err(error) => eprintln!("{error}"),
        }
    }

    fn frame(&mut self, host: &mut HostContext) -> Frame {
        if let Some(deadline) = self.batch {
            if host.now >= deadline {
                self.results
                    .sort_by(|left, right| left["name"].as_str().cmp(&right["name"].as_str()));
                self.send("/results", json!(self.results));
                self.send(
                    "/status",
                    json!(format!("Matches found · {}", self.results.len())),
                );
                self.batch = None;
            } else {
                host.request_frame_at(deadline)
            }
        }
        let bounds = Rect {
            size: host.viewport.size,
            ..Default::default()
        };
        let frame = syna::animation::Frame::new(host.now, self.ui.reduced_motion);
        let stats = self
            .surface
            .update_frame(&mut self.ui, bounds, frame)
            .unwrap();
        let caret = self
            .ui
            .input()
            .focus()
            .and_then(|owner| self.surface.screen().field_ref(owner))
            .and_then(|field| field.caret(&self.ui));
        host.set_ime_area(caret);
        let transaction = self
            .extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap();
        Frame { transaction, stats }
    }
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen::prelude::wasm_bindgen]
pub fn mount(
    canvas: syna_host_web::HtmlCanvasElement,
) -> Result<syna_host_web::Mount, wasm_bindgen::JsValue> {
    syna_host_web::mount(canvas, Search::new())
}

#[cfg(not(target_arch = "wasm32"))]
/// Search a local catalog with a streamed A2UI form.
#[derive(argh::FromArgs)]
struct Options {
    /// close after the first presented frame
    #[argh(switch)]
    smoke: bool,
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run() -> Result<(), String> {
    let options: Options = argh::from_env();
    let mut app = Search::new();
    app.smoke = options.smoke;
    syna_host_winit::run(
        app,
        #[allow(clippy::needless_update)] // live-inspector adds optional host fields
        syna_host_winit::Options {
            title: "Syna · App search".into(),
            size: Size {
                width: 620.,
                height: 520.,
            },
            minimum: Size {
                width: 480.,
                height: 400.,
            },
            ..Default::default()
        },
    )
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        syna::{
            a11y,
            host::{Key, MemoryClipboard, NamedKey, Viewport, Window},
        },
    };

    #[test]
    fn search_from_pointer_keyboard_and_accessibility() {
        let mut window = Window::new(Search::new(), || {});
        let mut clipboard = MemoryClipboard::default();
        let now = Duration::ZERO;
        let size = Size {
            width: 620.,
            height: 520.,
        };
        window.event(
            Event::Viewport(Viewport { size, scale: 1. }),
            now,
            &mut clipboard,
        );
        window.frame(now, &mut clipboard);
        let field = window.app.surface.entity("query").unwrap();
        let submit = window.app.surface.entity("submit").unwrap();
        let click = |window: &mut Window<Search>, owner, clipboard: &mut MemoryClipboard| {
            let bounds = window.app.ui.input().placement(owner).unwrap().bounds;
            let position = [
                bounds.x + bounds.size.width / 2.,
                bounds.y + bounds.size.height / 2.,
            ];
            for change in [
                PointerChange::Down(PointerButton::Primary),
                PointerChange::Up(PointerButton::Primary),
            ] {
                window.event(
                    Event::Pointer {
                        id: 0,
                        kind: Default::default(),
                        position,
                        change,
                        modifiers: Default::default(),
                    },
                    now,
                    clipboard,
                );
                window.frame(now, clipboard);
            }
        };
        click(&mut window, field, &mut clipboard);
        assert_eq!(window.app.ui.input().focus(), Some(field));
        for (key, text, control) in [
            (Key::Character("a".into()), None, true),
            (Key::Character("text".into()), Some("text".into()), false),
        ] {
            window.event(
                Event::Key {
                    key,
                    text,
                    modifiers: syna::input::Modifiers {
                        control,
                        ..Default::default()
                    },
                    pressed: true,
                    repeat: false,
                },
                now,
                &mut clipboard,
            );
        }
        assert_eq!(window.app.surface.data()["query"], "text");
        let selection = window
            .app
            .surface
            .screen()
            .field_ref(field)
            .unwrap()
            .editor()
            .selection();
        window.app.send("/status", json!("Ready"));
        window.frame(now, &mut clipboard);
        assert_eq!(window.app.ui.input().focus(), Some(field));
        assert_eq!(
            window
                .app
                .surface
                .screen()
                .field_ref(field)
                .unwrap()
                .editor()
                .selection(),
            selection
        );
        click(&mut window, submit, &mut clipboard);
        assert_eq!(window.app.surface.data()["results"][0]["id"], "notes");
        window.event(
            Event::Access(a11y::Request {
                owner: submit,
                target: a11y::ROOT,
                action: a11y::Action::Click,
                data: None,
            }),
            now,
            &mut clipboard,
        );
        for pressed in [true, false] {
            window.event(
                Event::Key {
                    key: Key::Named(NamedKey::Space),
                    text: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                },
                now,
                &mut clipboard,
            );
        }
        assert_eq!(window.app.submissions, vec![json!({"query":"text"}); 3]);
        window.app.send("/query", json!("audio"));
        window.frame(now, &mut clipboard);
        for pressed in [true, false] {
            window.event(
                Event::Key {
                    key: Key::Named(NamedKey::Space),
                    text: None,
                    pressed,
                    repeat: false,
                    modifiers: Default::default(),
                },
                now,
                &mut clipboard,
            );
        }
        assert_eq!(window.app.surface.data()["results"][0]["id"], "wave");
        window.frame(now, &mut clipboard);
        let first = window
            .app
            .surface
            .screen()
            .entity(&["results", "id:wave"])
            .unwrap();
        let later = Duration::from_secs(1);
        window.frame(later, &mut clipboard);
        assert_eq!(window.app.surface.data()["results"][0]["id"], "beat");
        assert_eq!(
            window.app.surface.screen().entity(&["results", "id:wave"]),
            Some(first)
        );
        window.event(
            Event::Access(a11y::Request {
                owner: first,
                target: a11y::ROOT,
                action: a11y::Action::Click,
                data: None,
            }),
            later,
            &mut clipboard,
        );
        assert!(
            window.app.surface.data()["detail"]
                .as_str()
                .unwrap()
                .starts_with("Wave")
        );
        assert_eq!(window.app.surface.entity("query"), Some(field));
        window.frame(later, &mut clipboard);
        let pixels = syna::render::cpu_frame(
            window.app.extractor.scene(),
            size.width as u16,
            size.height as u16,
        );
        let rgba = pixels.data_as_u8_slice();
        for key in ["id:beat", "id:mix", "id:wave"] {
            let owner = window
                .app
                .surface
                .screen()
                .entity(&["results", key])
                .unwrap();
            let bounds = window.app.ui.input().placement(owner).unwrap().bounds;
            let index = ((bounds.y + bounds.size.height / 2.) as usize * size.width as usize
                + bounds.x as usize
                + 12)
                * 4;
            assert_ne!(&rgba[index..index + 4], &rgba[..4], "clipped result {key}");
        }
        if let Some(path) = std::env::var_os("SYNA_CAPTURE") {
            std::fs::write(
                std::path::PathBuf::from(path).join(format!("{}.png", env!("CARGO_PKG_NAME"))),
                pixels.into_png().unwrap(),
            )
            .unwrap();
        }
    }
}
