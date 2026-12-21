//! One application, two schedulers. No native types cross into Counter.
use syna::{
    Rect, Ui,
    core::{Background, Entity, Label, PaintStyle, TextStyle},
    extract::Extractor,
    host::{Application, Event, Frame, HostContext, Key, NamedKey},
    input::{Button, PointerChange},
    messaging::{Handler, Messenger},
    text::Text,
};

pub fn fonts() -> Text {
    Text::new([dejavu::sans::regular().into()], 2 * 1024 * 1024).unwrap()
}

#[derive(Debug)]
pub enum Message {
    Increment,
}

pub struct Counter {
    ui: Ui,
    extractor: Extractor,
    label: Entity,
    count: u64,
    address: Option<Messenger<Message>>,
    presented: u64,
    smoke: bool,
}

impl Counter {
    pub fn new(smoke: bool) -> Self {
        let mut ui = Ui::default();
        ui.layout.set_text(fonts(), 1.);
        let panel = ui.column();
        ui.world
            .set(
                panel.0,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color: 0x182634ff,
                },
            )
            .unwrap();
        let label = panel.label(&mut ui, "Count: 0").0;
        ui.world.set(label, TextStyle::SIZE, 32.).unwrap();
        ui.world.set(label, TextStyle::COLOR, 0xe4f6ffff).unwrap();
        let hint = panel.label(&mut ui, "Click or press Space to increment");
        ui.world.set(hint.0, TextStyle::COLOR, 0x80e4caff).unwrap();
        Self {
            ui,
            extractor: Extractor::default(),
            label,
            count: 0,
            address: None,
            presented: 0,
            smoke,
        }
    }
}

impl Handler<Message, HostContext<'_>> for Counter {
    fn handle(&mut self, Message::Increment: Message, host: &mut HostContext<'_>) {
        self.count += 1;
        let title = format!("Count: {}", self.count);
        self.ui
            .world
            .set(self.label, Label::TEXT, title.clone())
            .unwrap();
        host.set_title(title);
        host.request_redraw();
    }
}

impl Application for Counter {
    type Message = Message;

    fn started(&mut self, address: Messenger<Message>, _: &mut HostContext<'_>) {
        self.address = Some(address);
    }

    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }

    fn event(&mut self, event: Event, host: &mut HostContext<'_>) {
        match event {
            Event::Pointer {
                change: PointerChange::Down(Button::Primary),
                ..
            }
            | Event::Key {
                key: Key::Named(NamedKey::Space),
                pressed: true,
                repeat: false,
                ..
            } => {
                self.address
                    .as_ref()
                    .unwrap()
                    .send(Message::Increment)
                    .unwrap();
            }
            Event::Key {
                key: Key::Named(NamedKey::Escape),
                pressed: true,
                ..
            } => host.close(),
            Event::Presented(epoch) => {
                if self.smoke && self.presented == 0 {
                    println!("First presentation at epoch {epoch}");
                    let address = self.address.as_ref().unwrap().clone();
                    std::thread::spawn(move || address.send(Message::Increment).unwrap());
                } else if self.smoke && epoch > self.presented && self.count == 1 {
                    println!("Worker message presented at epoch {epoch}");
                    host.close();
                }
                self.presented = epoch;
            }
            _ => {}
        }
    }

    fn frame(&mut self, host: &mut HostContext<'_>) -> Frame {
        let stats = self
            .ui
            .update(
                Rect {
                    size: host.viewport.size,
                    ..Default::default()
                },
                host.now,
            )
            .unwrap();
        let transaction = self
            .extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap();
        Frame { transaction, stats }
    }
}
