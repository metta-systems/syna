//! Deterministic host-side execution without a native window or GPU.
mod capture;
mod hosted;

pub use hosted::{Hosted, dispatch_input, replay_key};

mod script;

use {
    core::time::Duration,
    syna_a11y::{Action, NodeId, Request, Role, Window},
    syna_core::Size,
    syna_extract::Extractor,
    syna_input::{PointerChange, PointerKind},
    syna_scene::{Scene, Transaction},
    syna_widgets::Ui,
};

pub use {
    capture::Capture,
    script::{cli, parse, run_script, verify},
};

pub use syna_host::MemoryClipboard;

/// Keep key mapping and command policy in the application.
pub trait HeadlessApp {
    fn publish(&self, _scene: &Scene) {}
    fn scale_changed(&mut self, _scale: f32) {}
    fn presented(&mut self, _epoch: u64, _at: Duration) {}
    fn ui(&self) -> &Ui;
    fn input(&mut self, event: Event<'_>, at: Duration) -> Result<(), String>;
    fn frame(&mut self, size: Size, at: Duration) -> Frame<'_>;

    fn semantics(&self, window: &mut Window) {
        self.ui().accessibility(window, "Application", []);
    }
}

pub struct Frame<'a> {
    pub transaction: Option<Transaction>,
    pub extractor: &'a mut Extractor,
    pub next_deadline: Option<Duration>,
}

#[derive(Debug)]
pub enum Event<'a> {
    Tap([f32; 2]),
    Pointer {
        id: u64,
        kind: PointerKind,
        position: [f32; 2],
        change: PointerChange,
    },
    Key(&'a str),
    Text(&'a str),
    Scroll(f64),
    Magnify {
        position: [f32; 2],
        factor: f64,
    },
    Semantic(Request),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    Name(String),
    /// One-based position in a virtual list, across all mounted providers.
    Item(usize),
    Id(NodeId),
}

/// One measurement relative to the beginning of a pointer step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerSample {
    pub offset: Duration,
    pub position: [f32; 2],
    pub kind: PointerKind,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Step {
    Viewport {
        size: Size,
        scale: f32,
    },
    Advance(Duration),
    /// A single input or a chronological batch of moves, committed once.
    Pointer {
        id: u64,
        change: PointerChange,
        samples: Vec<PointerSample>,
    },
    Tap([f32; 2]),
    Key(String),
    Text(String),
    Scroll(f64),
    Magnify {
        position: [f32; 2],
        factor: f64,
    },
    Action(Target, Action),
    ExpectText(String),
    ExpectFocus(Target),
    /// Tick once at the same time and require a quiescent scene.
    ExpectIdle,
    Screenshot(String),
    DumpWorld(String),
    DumpAccessibility(String),
}

pub struct Runner<A> {
    app: A,
    now: Duration,
    size: Size,
    scale: f32,
    pixels: [u16; 2],
    scene: Scene,
    window: Window,
    deadline: Option<Duration>,
}

impl<A: HeadlessApp> Runner<A> {
    pub fn new(app: A) -> Self {
        Self {
            app,
            now: Duration::ZERO,
            size: Size::default(),
            scale: 1.,
            pixels: [0, 0],
            scene: Scene::default(),
            window: Window::default(),
            deadline: None,
        }
    }

    pub fn app(&self) -> &A {
        &self.app
    }

    pub fn window(&self) -> &Window {
        &self.window
    }

    pub fn now(&self) -> Duration {
        self.now
    }

    pub fn resolve(&self, target: &Target) -> Result<NodeId, String> {
        let mut matches = self.window.nodes.iter().filter(|(id, node)| match target {
            Target::Name(name) => {
                node.label.as_ref() == Some(name) || node.text_value() == Some(name.as_str())
            }
            Target::Item(position) => {
                node.role == Role::ListBoxOption
                    && node.position == position.checked_sub(1)
                    && *position > 0
            }
            Target::Id(key) => *id == key,
        });
        let Some((&id, _)) = matches.next() else {
            return Err(format!("missing or stale target {target:?}"));
        };
        if matches.next().is_some() {
            return Err(format!("ambiguous target {target:?}"));
        }
        Ok(id)
    }

    fn commit(&mut self) -> Result<(), String> {
        let mut presented = false;
        let frame = self.app.frame(self.size, self.now);
        if let Some(transaction) = frame.transaction {
            self.scene
                .apply(&transaction)
                .map_err(|error| format!("scene update failed: {error:?}"))?;
            frame.extractor.retire_through(self.scene.epoch);
            presented = true;
        }
        self.deadline = frame.next_deadline;
        if presented {
            self.app.publish(&self.scene);
            self.app.presented(self.scene.epoch, self.now);
        }
        self.app.semantics(&mut self.window);
        Ok(())
    }

    /// The first step must establish a viewport. Artifact requests are read-only.
    pub fn step(&mut self, step: &Step) -> Result<(), String> {
        if self.pixels[0] == 0 && !matches!(step, Step::Viewport { .. }) {
            return Err("start with a viewport".into());
        }
        let event = match step {
            Step::Viewport { size, scale } => {
                let dimensions = [size.width, size.height].map(|extent| (extent * scale).round());
                if !scale.is_finite()
                    || *scale <= 0.
                    || !dimensions
                        .iter()
                        .all(|value| (1.0..=16384.).contains(value))
                    || dimensions[0] * dimensions[1] > 16_777_216.
                {
                    return Err("invalid or oversized viewport".into());
                }
                self.size = *size;
                self.scale = *scale;
                self.app.scale_changed(*scale);
                self.pixels = dimensions.map(|value| value as u16);
                return self.commit();
            }
            Step::Advance(delta) => {
                self.now = self.now.checked_add(*delta).ok_or("clock overflow")?;
                return self.commit();
            }
            Step::Pointer {
                id,
                change,
                samples,
            } => {
                let Some(last) = samples.last() else {
                    return Err("empty pointer batch".into());
                };
                if (samples.len() > 1 && *change != PointerChange::Move)
                    || samples
                        .windows(2)
                        .any(|pair| pair[0].offset > pair[1].offset)
                    || samples.iter().any(|sample| {
                        core::mem::discriminant(&sample.kind) != core::mem::discriminant(&last.kind)
                            || !sample.position.iter().all(|value| value.is_finite())
                    })
                {
                    return Err("invalid pointer batch".into());
                }
                let end = self.now.checked_add(last.offset).ok_or("clock overflow")?;
                for sample in samples {
                    self.app.input(
                        Event::Pointer {
                            id: *id,
                            change: *change,
                            kind: sample.kind,
                            position: sample.position,
                        },
                        self.now + sample.offset,
                    )?;
                }
                self.now = end;
                return self.commit();
            }
            Step::Tap(position) => {
                if !position.iter().all(|value| value.is_finite()) {
                    return Err("invalid pointer position".into());
                }
                Event::Tap(*position)
            }
            Step::Magnify { position, factor } => {
                if !factor.is_finite()
                    || *factor <= 0.
                    || !position.iter().all(|value| value.is_finite())
                {
                    return Err("invalid magnification".into());
                }
                Event::Magnify {
                    position: *position,
                    factor: *factor,
                }
            }
            Step::Scroll(amount) => {
                if !amount.is_finite() {
                    return Err("invalid scroll distance".into());
                }
                Event::Scroll(*amount)
            }
            Step::Key(key) => Event::Key(key),
            Step::Text(text) => Event::Text(text),
            Step::Action(target, action) => {
                let id = self.resolve(target)?;
                if matches!(
                    action,
                    Action::SetValue | Action::SetTextSelection | Action::ReplaceSelectedText
                ) {
                    return Err(format!("{action:?} requires an action payload"));
                }
                let request = self
                    .window
                    .request(&self.app.ui().world, id, *action, None)
                    .ok_or_else(|| format!("{action:?} unavailable for {target:?}"))?;
                Event::Semantic(request)
            }
            Step::ExpectText(text) => {
                return self
                    .window
                    .nodes
                    .values()
                    .any(|node| {
                        node.text_value() == Some(text.as_str())
                            || node.label.as_ref() == Some(text)
                            || node.lines.as_ref().is_some_and(|lines| {
                                (0..lines.count()).any(|index| lines.line(index) == text)
                            })
                    })
                    .then_some(())
                    .ok_or_else(|| format!("expected text {text:?} absent from semantic tree"));
            }
            Step::ExpectFocus(target) => {
                let expected = self.resolve(target)?;
                let actual = self.window.focus();
                return (actual == expected)
                    .then_some(())
                    .ok_or_else(|| format!("expected focus {expected:?}, found {actual:?}"));
            }
            Step::ExpectIdle => {
                let epoch = self.scene.epoch;
                self.commit()?;
                if epoch != self.scene.epoch
                    || self.deadline.is_some()
                    || self.scene.sample(self.now).is_some()
                {
                    return Err(format!(
                        "expected idle, epoch {epoch} -> {}, deadline {:?}",
                        self.scene.epoch, self.deadline
                    ));
                }
                return Ok(());
            }
            Step::Screenshot(_) | Step::DumpWorld(_) | Step::DumpAccessibility(_) => return Ok(()),
        };
        self.app.input(event, self.now)?;
        self.commit()
    }
}

#[cfg(test)]
mod tests;
