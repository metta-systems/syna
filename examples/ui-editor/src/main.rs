mod files;
mod markup;
mod preview;
mod shell;

use {
    files::Pending,
    markup::Format,
    preview::Preview,
    shell::{CANVAS, PAGE, SOURCE},
    std::{path::PathBuf, sync::Arc},
    syna::{
        extract::Extractor,
        host::{
            Application, Event, FileDialog, Frame, HostContext, Key as HostKey, NamedKey, Scroll,
        },
        messaging::Handler,
        prelude::*,
        qml, slint,
    },
    syna_declarative::{Registry, Screen, syntax},
};

#[derive(argh::FromArgs)]
/// Edit and preview UI markup.
struct Options {
    /// close after the first presented frame
    #[argh(switch)]
    smoke: bool,
    /// markup file to open
    #[argh(positional)]
    path: Option<PathBuf>,
    /// blink the insertion caret every half second
    #[argh(switch)]
    blink_caret: bool,
    /// run a headless replay
    #[argh(option)]
    headless: Option<PathBuf>,
    /// directory for captures
    #[argh(option, default = "PathBuf::from(\"target/ui-editor\")")]
    output: PathBuf,
}

fn main() -> Result<(), String> {
    let options: Options = argh::from_env();
    let (format, source) = if let Some(path) = &options.path {
        files::read(path)?
    } else {
        (Format::Syna, Format::Syna.starter())
    };
    let create = || {
        let mut app = Editor::new(
            format,
            source.clone(),
            options.path.clone(),
            options.headless.is_some(),
        );
        app.smoke = options.smoke;
        app.ui.blink_caret = options.blink_caret;
        app
    };
    if let Some(script) = &options.headless {
        #[cfg(feature = "headless")]
        return syna::headless::run_script(
            || syna::headless::Hosted::new(create()),
            script,
            &options.output,
        );
        #[cfg(not(feature = "headless"))]
        {
            let _ = (script, options.output);
            return Err("Enable --features headless".into());
        }
    }
    #[cfg(feature = "desktop")]
    #[allow(clippy::needless_update)]
    return syna_host_winit::run(
        create(),
        syna_host_winit::Options {
            title: "Syna UI Editor".into(),
            size: Size {
                width: 1280.,
                height: 820.,
            },
            minimum: Size {
                width: 940.,
                height: 580.,
            },
            ..Default::default()
        },
    );
    #[cfg(not(feature = "desktop"))]
    {
        let _ = create;
        Err("Enable desktop or use --headless".into())
    }
}

struct Editor {
    smoke: bool,
    ui: Ui,
    screen: Screen<&'static str>,
    preview: Preview,
    preview_width: Signal<f32>,
    extractor: Extractor,
    source: String,
    saved: String,
    format: Format,
    path: Option<PathBuf>,
    status: String,
    size: Size,
    pointer: [f32; 2],
    refresh: bool,
    menu: bool,
    panel: bool,
    first: usize,
    generation: usize,
    pending: Option<Pending>,
    replay: bool,
}

impl Editor {
    fn new(format: Format, source: String, path: Option<PathBuf>, replay: bool) -> Self {
        let mut ui = Ui::default();
        let resources = if replay {
            syna_yaru::Resources::default()
        } else {
            syna_yaru::Resources::installed()
        };
        let colors = resources.install_theme(&mut ui, dejavu::sans::regular().into());
        ui.world
            .set_theme(syna::style::Style::SHEET, Some(syna_yaru::toolbar(colors)))
            .unwrap();
        let screen = shell::shell(&mut ui);
        let preview_width = ui.world.signal(572.);
        let mut app = Self {
            preview_width,
            smoke: false,
            ui,
            screen,
            preview: Preview::default(),
            extractor: Extractor::default(),
            source: String::new(),
            saved: String::new(),
            format,
            path: None,
            status: String::new(),
            size: Size::default(),
            pointer: [0.; 2],
            refresh: true,
            menu: false,
            panel: true,
            first: 0,
            generation: 0,
            pending: None,
            replay,
        };
        app.load(format, source, path);
        app
    }

    fn canvas(&self) -> Container {
        Container(self.screen.entity(CANVAS).unwrap())
    }

    fn load(&mut self, format: Format, source: String, path: Option<PathBuf>) {
        self.format = format;
        self.path = path;
        self.source = source;
        self.saved = self.source.clone();
        self.screen
            .field(SOURCE)
            .unwrap()
            .set_text(&mut self.ui, &self.source);
        self.first = 0;

        if let Some(previous) = self.preview.screen.take() {
            previous.unmount(&mut self.ui)
        }
        self.preview = Preview::default();
        self.render();
    }

    fn render(&mut self) {
        let canvas = self.canvas();
        let previous: Vec<_> = self
            .preview
            .samples
            .iter()
            .map(|sample| sample.path.clone())
            .collect();
        let result = self.format.parse(&self.source).and_then(|doc| {
            self.preview
                .mount(&mut self.ui, canvas, doc, self.preview_width)
        });
        if previous
            .iter()
            .ne(self.preview.samples.iter().map(|sample| &sample.path))
        {
            self.generation += 1;
        }
        self.status = match result {
            Ok(()) => format!(
                "{}   ·   {} bytes   ·   Live preview",
                self.format.name(),
                self.source.len()
            ),
            Err(error) => format!("{error}   ·   Preview paused"),
        };
        self.refresh = true;
    }

    fn edit(&mut self) {
        let Some(owner) = self.ui.input().focus() else {
            return;
        };
        let Some(field) = self.screen.field_ref(owner) else {
            return;
        };
        let text = field.editor().text();
        if self.screen.entity(SOURCE) == Some(owner) {
            if text != self.source {
                self.source = text.to_owned();
                self.render();
            }
            return;
        }
        for index in self.first..(self.first + PAGE).min(self.preview.samples.len()) {
            if self
                .screen
                .entity(&["body", "left", "samples", &self.row_path(index), "count"])
                != Some(owner)
            {
                continue;
            }
            let sample = &mut self.preview.samples[index];
            let limit = sample.limit();
            let Some(count) = text.parse::<usize>().ok().filter(|&value| value <= limit) else {
                self.status = format!("Enter a whole number between 0 and {limit}.");
                self.refresh = true;
                return;
            };
            if count != sample.count {
                sample.count = count;
                self.render();
            }
            break;
        }
    }

    fn command(
        &mut self,
        name: &str,
        owner: Option<Entity>,
        host: &mut HostContext,
    ) -> Result<(), String> {
        self.refresh = true;
        if self.pending.is_some() && !matches!(name, "save" | "cancel" | "discard") {
            return Ok(());
        }
        let open = self.menu;
        self.menu = false;
        match name {
            "menu" => self.menu = !open,
            "blink" => self.ui.blink_caret = !self.ui.blink_caret,
            "select" => {
                if let Some(format) = Format::ALL
                    .into_iter()
                    .find(|format| self.screen.entity(&["menu", format.name()]) == owner)
                {
                    self.ask(Pending::New(format), host)
                }
            }
            "save" | "saveAs" => self.save(name == "saveAs", host)?,
            "open" => self.ask(Pending::Open, host),
            "discard" => self.resume(host),
            "cancel" => self.pending = None,
            "toggle" => self.panel = !self.panel,
            "previous" => self.first = self.first.saturating_sub(PAGE),
            "next" => self.first += PAGE,
            "check" | "less" | "more" => {
                for index in self.first..(self.first + PAGE).min(self.preview.samples.len()) {
                    if self
                        .screen
                        .entity(&["body", "left", "samples", &self.row_path(index), name])
                        == owner
                    {
                        let item = &mut self.preview.samples[index];
                        match name {
                            "check" => item.enabled = !item.enabled,
                            "less" => item.count = item.count.saturating_sub(1),
                            _ => item.count = (item.count + 1).min(item.limit()),
                        }
                        self.render();
                        break;
                    }
                }
            }
            _ => (),
        }
        Ok(())
    }

    fn route(&mut self, event: Event, host: &mut HostContext) -> Result<(), String> {
        if let Event::FileChosen(dialog, result) = event {
            host.request_redraw();
            self.refresh = true;
            return self.chosen(dialog, result, host);
        }
        match &event {
            Event::CloseRequested => {
                self.menu = false;
                host.cancel_close();
                self.ask(Pending::Close, host);
                self.refresh = true;
                host.request_redraw();
                return Ok(());
            }
            Event::Key {
                key,
                modifiers,
                pressed: true,
                ..
            } => {
                if self.menu
                    && matches!(key, HostKey::Named(NamedKey::ArrowDown | NamedKey::ArrowUp))
                {
                    let options =
                        Format::ALL.map(|format| self.screen.entity(&["menu", format.name()]));
                    let current = options
                        .iter()
                        .position(|&owner| owner == self.ui.input().focus())
                        .unwrap_or(0);
                    let step = if matches!(key, HostKey::Named(NamedKey::ArrowDown)) {
                        1
                    } else {
                        options.len() - 1
                    };
                    if let Some(target) = options[(current + step) % options.len()] {
                        self.ui
                            .change_focus(|input, world| input.focus_entity(world, target));
                        host.request_redraw();
                    }
                    return Ok(());
                }
                let command = match key {
                    HostKey::Named(NamedKey::Escape) if self.menu || self.pending.is_some() => {
                        Some("cancel")
                    }
                    HostKey::Character(letter) if modifiers.control || modifiers.meta => {
                        match letter.to_ascii_lowercase().as_str() {
                            "s" if modifiers.shift => Some("saveAs"),
                            "s" => Some("save"),
                            "o" => Some("open"),
                            "n" => Some("menu"),
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(command) = command {
                    host.request_redraw();
                    return self.command(command, None, host);
                }
            }
            Event::Pointer {
                position, change, ..
            } => {
                self.pointer = *position;
                if self.menu
                    && matches!(change, PointerChange::Down(_))
                    && self
                        .screen
                        .entity(&["menu"])
                        .is_some_and(|root| !self.ui.input().contains_point(root, *position))
                {
                    host.request_redraw();
                    return self.command("cancel", None, host);
                }
            }
            Event::Scroll(delta) => {
                let delta = match delta {
                    Scroll::Lines([_, y]) => y * 36.,
                    Scroll::Pixels([_, y]) => *y,
                };
                let canvas = self.canvas();
                if self.ui.input().contains_point(canvas.0, self.pointer) {
                    if let Some(screen) = self.preview.screen.as_mut()
                        && let Ok(handle) =
                            screen.export::<syna_markdown_view::MarkdownView>("document")
                        && self.ui.input().contains_point(handle.entity, self.pointer)
                        && let Some(view) = screen.instance_mut(handle)
                    {
                        view.scroll(-delta);
                    } else {
                        self.preview
                            .scroll
                            .scroll(&mut self.ui, canvas, [0., delta]);
                    }
                } else if self
                    .ui
                    .input()
                    .contains_point(self.screen.entity(SOURCE).unwrap(), self.pointer)
                {
                    self.screen.field(SOURCE).unwrap().scroll(-delta);
                }
                host.request_redraw();
                return Ok(());
            }
            _ => (),
        }
        let canvas = self.canvas();
        let in_preview = match &event {
            Event::Pointer { position, .. } => {
                !self.menu && self.ui.input().contains_point(canvas.0, *position)
            }
            Event::Access(request) => self
                .preview
                .screen
                .as_ref()
                .is_some_and(|screen| screen.field_ref(request.owner).is_some()),
            _ => self.ui.input().focus().is_some_and(|owner| {
                self.preview
                    .screen
                    .as_ref()
                    .is_some_and(|screen| screen.field_ref(owner).is_some())
            }),
        };
        if in_preview && let Some(screen) = &mut self.preview.screen {
            screen.dispatch(&mut self.ui, event, host);
            return Ok(());
        }
        let editing = matches!(
            event,
            Event::Key { pressed: true, .. } | Event::Commit(_) | Event::Access(_)
        );
        if let Some(action @ Action::Activate(button)) =
            self.screen.dispatch(&mut self.ui, event, host)
        {
            if let Some(&command) = self.screen.command(&self.ui, action) {
                return self.command(command, Some(button.0), host);
            }
        } else if editing {
            self.edit();
        }
        Ok(())
    }
}

impl Handler<(), HostContext<'_>> for Editor {
    fn handle(&mut self, _: (), _: &mut HostContext) {}
}

impl Application for Editor {
    type Message = ();

    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }

    fn semantics(&self, window: &mut syna::a11y::Window) {
        let mut providers = self.screen.providers(&self.ui);
        if let Some(screen) = &self.preview.screen {
            providers.extend(screen.providers(&self.ui));
        }
        self.ui.accessibility(window, "Syna UI Editor", providers)
    }

    fn event(&mut self, event: Event, host: &mut HostContext) {
        if self.smoke && matches!(event, Event::Presented(_)) {
            host.close();
            return;
        }
        if let Err(error) = self.route(event, host) {
            self.status = error;
            self.refresh = true;
            host.request_redraw();
        }
    }

    fn frame(&mut self, host: &mut HostContext) -> Frame {
        let size = host.viewport.size;
        if self.size != size {
            self.ui
                .world
                .set_signal(self.preview_width, (size.width * 0.5 - 68.).max(1.))
                .unwrap();
        }
        if self.refresh || self.size != size {
            self.rebuild(size);
            host.set_title(format!("{} — Syna UI Editor", self.title()));
        }
        let mut frame = syna::animation::Frame::new(host.now, self.replay);
        self.screen.update(&mut self.ui, &mut frame).unwrap();
        if let Some(screen) = &mut self.preview.screen {
            screen.update(&mut self.ui, &mut frame).unwrap();
        }
        let canvas = self.canvas();
        let stats = self
            .ui
            .update_frame_with_layout(
                Rect {
                    size,
                    ..Default::default()
                },
                frame,
                |ui| {
                    let mut changed = self.screen.after_layout(ui)?;
                    if let Some(screen) = &mut self.preview.screen {
                        changed |= screen.after_layout(ui)?;
                    }
                    changed |= self.preview.scroll.after_layout(ui, canvas);
                    Ok(changed)
                },
            )
            .unwrap();
        let caret = self
            .ui
            .input()
            .focus()
            .and_then(|owner| {
                self.screen
                    .field_ref(owner)
                    .or_else(|| self.preview.screen.as_ref()?.field_ref(owner))
            })
            .and_then(|field| field.caret(&self.ui));
        host.set_ime_area(caret);
        let transaction = self
            .extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap();
        Frame { transaction, stats }
    }
}

#[cfg(test)]
mod tests;
