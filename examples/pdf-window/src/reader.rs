mod actions;
mod files;
mod icons;
mod layout;

use {
    files::Pending,
    layout::Model,
    std::{
        sync::{Arc, mpsc},
        time::Duration,
    },
    syna::{
        extract::Extractor,
        host::{
            Application, Event, FileDialog, Frame, HostContext, Key as HostKey, NamedKey, Scroll,
        },
        messaging::{Handler, Messenger},
        prelude::*,
    },
    syna_declarative::{
        Collection, Input as Binding, Registry, Screen, Type,
        syntax::{self, Expr},
    },
    syna_pdf_view::{PdfAction, PdfView},
    syna_text_field::TextField,
};

const PREVIEWS: usize = 3;
const BOOKMARKS: usize = 7;

pub const SAMPLE: &[u8] = include_bytes!("../assets/field-guide.pdf");

pub enum Message {
    Ready,
    Loaded(Result<(String, Vec<u8>), String>),
    Written(Result<String, String>),
}

pub struct Reader {
    ui: Ui,
    screen: Screen<&'static str>,
    model: Model,
    extractor: Extractor,
    title: String,
    initial: Option<Vec<u8>>,
    status: String,
    address: Option<Messenger<Message>>,
    replay: Option<mpsc::Receiver<()>>,
    smoke: bool,
    submitted: Option<u64>,
    presented: Option<u64>,
    side: bool,
    outline: bool,
    start: usize,
    last_page: Option<usize>,
    editing: bool,
    focus_field: bool,
    mark: usize,
    query: String,
    hit: Option<usize>,
    pending: Option<Pending>,
    suspended_field: Option<String>,
    saving: Option<String>,
    io: bool,
    captured: bool,
    pointer: [f32; 2],
}

impl Reader {
    pub fn new(title: String, bytes: Vec<u8>, replay: bool, smoke: bool) -> Self {
        let mut ui = Ui::default();
        let resources = if replay || cfg!(test) {
            syna_yaru::Resources::default()
        } else {
            syna_yaru::Resources::installed()
        };
        let colors = resources.install_theme(&mut ui, dejavu::sans::regular().into());
        ui.set_icon_resolver(resources.symbolic_icons(icons::fallback));
        ui.world
            .set_theme(syna::style::Style::SHEET, Some(syna_yaru::toolbar(colors)))
            .unwrap();
        let (screen, model) = Model::mount(&mut ui);
        let mut reader = Self {
            ui,
            screen,
            model,
            extractor: Extractor::default(),
            title,
            initial: Some(bytes),
            status: "Opening…".into(),
            address: None,
            replay: None,
            smoke,
            submitted: None,
            presented: None,
            side: true,
            outline: false,
            start: 0,
            last_page: None,
            editing: false,
            focus_field: false,
            mark: 0,
            query: String::new(),
            hit: None,
            pending: None,
            suspended_field: None,
            saving: None,
            io: false,
            captured: false,
            pointer: [0.; 2],
        };
        if replay {
            let (sender, receiver) = mpsc::channel();
            reader
                .pdf()
                .connect(move || {
                    let _ = sender.send(());
                })
                .unwrap();
            reader.replay = Some(receiver);
        }
        reader
    }

    fn pdf(&self) -> &PdfView {
        self.screen
            .instance(self.screen.export::<PdfView>("document").unwrap())
            .unwrap()
    }

    fn parts(&mut self) -> (&mut PdfView, &mut Ui) {
        let handle = self.screen.export::<PdfView>("document").unwrap();
        (self.screen.instance_mut(handle).unwrap(), &mut self.ui)
    }

    fn open(&mut self, bytes: Vec<u8>) -> Result<(), String> {
        self.start = 0;
        self.last_page = None;
        self.hit = None;
        self.query.clear();
        self.suspended_field = None;
        self.set_field("find", "");
        self.editing = false;
        self.mark = 0;
        self.status = "Opening…".into();
        let (view, ui) = self.parts();
        view.open(ui, bytes)?;
        view.request_outline()
    }

    fn poll(&mut self, host: &mut HostContext) {
        let (view, ui) = self.parts();
        let rewriting = view.editing();
        let result = view.poll(ui);
        if let Err(error) = result {
            self.status = error;
        } else if rewriting && !view.editing() {
            self.status = "Text updated.".into();
            self.hit = None;
        } else if self.status == "Opening…" && self.pdf().page_count() > 0 {
            self.status = "Select text to copy, highlight or replace it.".into();
        }
        let (view, _) = self.parts();
        if let Some(output) = view.take_export() {
            self.write_copy(output, host);
        }
        host.request_redraw();
    }

    fn settle(&mut self, host: &mut HostContext) {
        while self.pdf().busy()
            && let Some(receiver) = &self.replay
        {
            receiver
                .recv_timeout(Duration::from_secs(15))
                .expect("PDF worker wake");
            self.poll(host);
        }
    }
}

impl Handler<Message, HostContext<'_>> for Reader {
    fn handle(&mut self, message: Message, host: &mut HostContext<'_>) {
        match message {
            Message::Ready => self.poll(host),
            other => self.file_result(other, host),
        }
    }
}

impl Application for Reader {
    type Message = Message;

    fn started(&mut self, address: Messenger<Message>, host: &mut HostContext<'_>) {
        self.address = Some(address.clone());
        if self.replay.is_none() {
            self.pdf()
                .connect(move || {
                    let _ = address.send(Message::Ready);
                })
                .unwrap();
        }
        let bytes = self.initial.take().unwrap();
        if let Err(error) = self.open(bytes) {
            self.status = error;
        }
        host.set_title(format!("{} — Syna PDF", self.title));
    }

    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }

    fn semantics(&self, window: &mut syna::a11y::Window) {
        self.ui.accessibility(
            window,
            &self.title,
            self.screen.providers_for(&self.ui, Some(window)),
        );
    }

    fn event(&mut self, event: Event, host: &mut HostContext<'_>) {
        if let Err(error) = self.route(event, host) {
            self.status = error;
            host.request_redraw();
        }
    }

    fn frame(&mut self, host: &mut HostContext<'_>) -> Frame {
        self.draw(host)
    }
}

#[cfg(test)]
mod tests;
