//! An ink scratchpad. Space replays synthetic pen input, Backspace clears.
use {
    core::time::Duration,
    std::collections::HashMap,
    syna::{
        Input, InputEvent, PenData, PenTool, PointerButton, PointerChange, PointerKind, Rect, Size,
        Ui,
        absolute::{Absolute, AbsolutePlacement},
        core::{Attached, Background, Entity, Label, PaintStyle, TextStyle},
        extract::Extractor,
        host::{Application, Event, Frame, HostContext, Key, NamedKey},
        input::Interactive,
        messaging::Handler,
        paint::{Brush, Layer, PathEl, Point, Shape},
        text::Text,
    },
};

const PAPER: u32 = 0xfffcf4ff;
const HEADER: f32 = 104.;
const STEPS: u32 = 160;
const REPLAY_ID: u64 = u64::MAX;

fn synthetic(step: u32, size: Size) -> Event {
    let fraction = step as f32 / STEPS as f32;
    let angle = fraction * core::f32::consts::TAU;
    let height = (size.height - HEADER).max(0.);
    Event::Pointer {
        id: REPLAY_ID,
        position: [
            size.width * (0.1 + 0.8 * fraction),
            HEADER + height * (0.5 + 0.23 * (angle * 2.).sin()),
        ],
        kind: PointerKind::Pen(PenData {
            pressure: Some((angle * 1.5).sin().abs()),
            tilt: Some([48. * angle.cos(), 48. * angle.sin()]),
            ..Default::default()
        }),
        change: match step {
            0 => PointerChange::Down(PointerButton::Primary),
            STEPS => PointerChange::Up(PointerButton::Primary),
            _ => PointerChange::Move,
        },
        modifiers: Default::default(),
    }
}

struct Pad {
    ui: Ui,
    extractor: Extractor,
    canvas: Entity,
    status: Entity,
    strokes: HashMap<u64, Point>,
    ink: Vec<Layer>,
    preview: Option<Layer>,
    replay: Option<u32>,
}

impl Pad {
    fn new() -> Self {
        let mut ui = Ui::default();
        ui.layout.set_text(
            Text::new([dejavu::sans::regular().into()], 1024 * 1024).unwrap(),
            1.,
        );
        let root = ui.container(Absolute::default());
        let canvas = root.child(&mut ui, Absolute::default()).0;
        ui.world.insert(canvas, Interactive::default()).unwrap();
        ui.world
            .set(
                canvas,
                Attached::<AbsolutePlacement>::VALUE,
                AbsolutePlacement {
                    left: Some(0.),
                    right: Some(0.),
                    top: Some(HEADER),
                    bottom: Some(0.),
                    ..Default::default()
                },
            )
            .unwrap();
        for (entity, color) in [(root.0, 0x152840ff), (canvas, PAPER)] {
            ui.world
                .set(
                    entity,
                    PaintStyle::BACKGROUND,
                    Background {
                        bounds: None,
                        color,
                    },
                )
                .unwrap();
        }
        let mut label = |text: &str, top, size, color| {
            let entity = root.label(&mut ui, text).0;
            ui.world
                .set(
                    entity,
                    Attached::<AbsolutePlacement>::VALUE,
                    AbsolutePlacement {
                        left: Some(24.),
                        top: Some(top),
                        right: Some(16.),
                        ..Default::default()
                    },
                )
                .unwrap();
            ui.world.set(entity, TextStyle::SIZE, size).unwrap();
            ui.world.set(entity, TextStyle::COLOR, color).unwrap();
            entity
        };
        label("Ink pad", 12., 24., 0xffffffff);
        label(
            "Draw on the page    /    Space to replay    /    Backspace to clear",
            47.,
            14.,
            0xcddbe8ff,
        );
        let status = label("Synthetic pen", 72., 15., 0x74e4caff);
        Self {
            ui,
            extractor: Extractor::default(),
            canvas,
            status,
            strokes: HashMap::new(),
            ink: Vec::new(),
            preview: None,
            replay: Some(0),
        }
    }

    fn line(from: Point, to: Point, color: u32, width: f64) -> Layer {
        Layer::Stroke {
            shape: Shape::Path([PathEl::MoveTo(from), PathEl::LineTo(to)].into()),
            brush: Brush::Solid(color),
            width,
        }
    }

    fn sample(&mut self, event: Event, now: Duration) {
        let Event::Pointer {
            id,
            kind,
            position,
            change,
            modifiers,
        } = event
        else {
            return;
        };
        self.ui.dispatch(&InputEvent {
            at: now,
            modifiers,
            input: Input::Pointer {
                id,
                kind,
                position,
                change,
            },
        });
        let point = Point::new(position[0] as f64, (position[1] - HEADER) as f64);
        let pressure = kind.pressure().map(|value| value.clamp(0., 1.));
        let (tool, tilt, color) = match kind {
            PointerKind::Pen(data) => (
                if data.tool == PenTool::Eraser {
                    "Eraser"
                } else {
                    "Pen"
                },
                data.tilt,
                if data.tool == PenTool::Eraser {
                    PAPER
                } else {
                    0x155f68ff
                },
            ),
            PointerKind::Touch { .. } => ("Touch", None, 0xca5238ff),
            PointerKind::Mouse => ("Mouse", None, 0x3856acff),
            PointerKind::Unknown => ("Pointer", None, 0x3856acff),
        };
        let pressure_text = pressure.map_or_else(|| "—".into(), |value| format!("{value:.2}"));
        let tilt_text = tilt.map_or_else(|| "—".into(), |[x, y]| format!("{x:.0}°, {y:.0}°"));
        let source = if id == REPLAY_ID { "Synthetic " } else { "" };
        self.ui
            .world
            .set(
                self.status,
                Label::TEXT,
                format!("{source}{tool}   ·   Pressure {pressure_text}   ·   Tilt {tilt_text}"),
            )
            .unwrap();
        self.preview = tilt
            .filter(|_| {
                change != PointerChange::Cancel
                    && self.ui.input().contains_point(self.canvas, position)
            })
            .map(|[x, y]| {
                Self::line(
                    point,
                    Point::new(point.x + x as f64, point.y + y as f64),
                    0xf0773aff,
                    2.,
                )
            });
        match change {
            PointerChange::Down(PointerButton::Primary)
                if self.ui.input().capture(id) == Some(self.canvas) =>
            {
                self.strokes.insert(id, point);
            }
            PointerChange::Cancel => {
                self.strokes.remove(&id);
                return;
            }
            PointerChange::Move | PointerChange::Up(PointerButton::Primary) => {}
            _ => return,
        }
        if let Some(previous) = self.strokes.get_mut(&id) {
            let width = 2. + 24. * f64::from(pressure.unwrap_or(0.18));
            if point == *previous {
                let radius = width / 2.;
                self.ink.push(Layer::Fill {
                    shape: Shape::Rounded {
                        rect: syna::paint::Rect::new(
                            point.x - radius,
                            point.y - radius,
                            point.x + radius,
                            point.y + radius,
                        ),
                        radius,
                    },
                    brush: Brush::Solid(color),
                });
            } else {
                self.ink.push(Self::line(*previous, point, color, width));
            }
            *previous = point;
        }
        if matches!(change, PointerChange::Up(_)) {
            self.strokes.remove(&id);
        }
    }

    fn stop(&mut self, now: Duration) {
        self.replay = None;
        self.preview = None;
        for (id, _) in self.strokes.drain() {
            self.ui.dispatch(&InputEvent {
                at: now,
                modifiers: Default::default(),
                input: Input::Pointer {
                    id,
                    kind: PointerKind::Unknown,
                    position: [0.; 2],
                    change: PointerChange::Cancel,
                },
            });
        }
    }
}

impl Handler<(), HostContext<'_>> for Pad {
    fn handle(&mut self, _: (), _: &mut HostContext<'_>) {}
}

impl Application for Pad {
    type Message = ();

    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }

    fn event(&mut self, event: Event, host: &mut HostContext<'_>) {
        match event {
            Event::Pointer { change, .. } => {
                if self.replay.is_some() {
                    if !matches!(change, PointerChange::Down(_)) {
                        return;
                    }
                    self.stop(host.now);
                }
                self.sample(event, host.now);
            }
            Event::Focus(focused) => {
                if !focused {
                    self.stop(host.now);
                }
                self.ui.dispatch(&InputEvent {
                    at: host.now,
                    modifiers: Default::default(),
                    input: Input::Focus(focused),
                });
            }
            Event::Key {
                key: Key::Named(key @ (NamedKey::Space | NamedKey::Backspace)),
                pressed: true,
                repeat: false,
                ..
            } => {
                self.stop(host.now);
                self.ink.clear();
                self.ui
                    .world
                    .set(self.status, Label::TEXT, String::from("Ready"))
                    .unwrap();
                if key == NamedKey::Space {
                    self.replay = Some(0);
                }
            }
            _ => return,
        }
        host.request_redraw();
    }

    fn frame(&mut self, host: &mut HostContext<'_>) -> Frame {
        let bounds = Rect {
            size: host.viewport.size,
            ..Default::default()
        };
        if let Some(step) = self.replay {
            if self.ui.input().placement(self.canvas).is_some() {
                self.sample(synthetic(step, bounds.size), host.now);
                self.replay = (step < STEPS).then_some(step + 1);
            }
            if self.replay.is_some() {
                host.request_frame_at(host.now + Duration::from_millis(12));
            }
        }
        let layers = self
            .ink
            .iter()
            .chain(&self.preview)
            .cloned()
            .collect::<Vec<_>>();
        self.ui
            .world
            .set(self.canvas, PaintStyle::LAYERS, layers.into())
            .unwrap();
        let stats = self.ui.update(bounds, host.now).unwrap();
        let transaction = self
            .extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap();
        Frame { transaction, stats }
    }
}

#[cfg(feature = "headless")]
fn main() -> Result<(), String> {
    syna::headless::cli(|| syna::headless::Hosted::new(Pad::new()))
}

#[cfg(not(feature = "headless"))]
fn main() -> Result<(), String> {
    syna_host_winit::run(
        Pad::new(),
        syna_host_winit::Options {
            title: "Syna · Ink pad".into(),
            minimum: Size {
                width: 530.,
                height: 300.,
            },
            ..Default::default()
        },
    )
}

#[cfg(test)]
mod tests;
