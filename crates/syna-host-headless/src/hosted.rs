use {
    super::{Event, Frame, HeadlessApp, MemoryClipboard},
    core::time::Duration,
    syna_core::Size,
    syna_host::{Application, Event as Input, Key, Modifiers, NamedKey, Scroll, Viewport, Window},
    syna_input::{Button, PointerChange},
};

/// Script key names map to the same portable keys as native input.
pub fn replay_key(name: &str) -> Result<(Key, Modifiers), String> {
    let mut modifiers = Modifiers::default();
    let mut parts = name.split('+');
    let key = parts.next_back().unwrap();
    for modifier in parts {
        match modifier {
            "Shift" => modifiers.shift = true,
            "Ctrl" => modifiers.control = true,
            "Alt" => modifiers.alt = true,
            "Meta" => modifiers.meta = true,
            _ => return Err(format!("unsupported modifier {modifier}")),
        }
    }
    if let Some(named) = NamedKey::from_name(key) {
        return Ok((Key::Named(named), modifiers));
    }
    if key.chars().count() == 1 {
        return Ok((Key::Character(key.into()), modifiers));
    }
    Err(format!("unsupported key {name}"))
}

/// A script step pumps one bounded dispatch turn at the virtual clock time.
pub struct Hosted<A: Application> {
    pub window: Window<A>,
    clipboard: MemoryClipboard,
    files: std::collections::VecDeque<Result<Option<String>, String>>,
    scale: f64,
}

impl<A: Application> Hosted<A> {
    pub fn new(app: A) -> Self {
        Self {
            window: Window::new(app, || {}),
            clipboard: MemoryClipboard::default(),
            files: Default::default(),
            scale: 1.,
        }
    }

    /// Queue the next picker result. Unscripted dialogs cancel.
    pub fn queue_file(&mut self, result: Result<Option<String>, String>) {
        self.files.push_back(result);
    }

    fn deliver(&mut self, event: Input, at: Duration) {
        self.window.event(event, at, &mut self.clipboard);
    }
}

impl<A: Application> HeadlessApp for Hosted<A> {
    fn ui(&self) -> &syna_widgets::Ui {
        self.window.app.ui()
    }

    fn semantics(&self, window: &mut syna_a11y::Window) {
        self.window.app.semantics(window)
    }

    fn publish(&self, scene: &syna_scene::Scene) {
        if let Some(presentation) = self.window.app.presentation() {
            presentation.publish(scene);
            presentation.acknowledge();
        }
    }

    fn scale_changed(&mut self, scale: f32) {
        self.scale = scale.into();
    }

    fn presented(&mut self, epoch: u64, at: Duration) {
        self.deliver(Input::Presented(epoch), at);
    }

    fn input(&mut self, event: Event<'_>, at: Duration) -> Result<(), String> {
        dispatch_input(event, |input| self.deliver(input, at))
    }

    fn frame(&mut self, size: Size, at: Duration) -> Frame<'_> {
        self.deliver(
            Input::Viewport(Viewport {
                size,
                scale: self.scale,
            }),
            at,
        );
        self.window.dispatch(at, &mut self.clipboard);
        if let Some(dialog) = self.window.requests.file_dialog.take() {
            let result = self.files.pop_front().unwrap_or(Ok(None));
            self.deliver(Input::FileChosen(dialog, result), at);
        }
        let transaction = self.window.frame(at, &mut self.clipboard).transaction;
        let next_deadline = if self.window.pending() || self.window.due(at) {
            Some(at)
        } else {
            self.window.deadline()
        };
        Frame {
            transaction,
            next_deadline,
            extractor: self.window.app.extractor(),
        }
    }
}

/// Translate a replay event using the same key and pointer policy on any host.
pub fn dispatch_input(event: Event<'_>, mut deliver: impl FnMut(Input)) -> Result<(), String> {
    match event {
        Event::Pointer {
            id,
            kind,
            position,
            change,
        } => deliver(Input::Pointer {
            id,
            kind,
            position,
            change,
            modifiers: Default::default(),
        }),
        Event::Tap(position) => {
            for change in [
                PointerChange::Down(Button::Primary),
                PointerChange::Up(Button::Primary),
            ] {
                deliver(Input::Pointer {
                    id: 0,
                    kind: Default::default(),
                    position,
                    change,
                    modifiers: Modifiers::default(),
                });
            }
        }
        Event::Key(name) => {
            let (key, modifiers) = replay_key(name)?;
            for pressed in [true, false] {
                let text = match &key {
                    Key::Character(value) if pressed && !modifiers.control && !modifiers.meta => {
                        Some(value.clone())
                    }
                    Key::Named(NamedKey::Space) if pressed => Some(" ".into()),
                    _ => None,
                };
                deliver(Input::Key {
                    key: key.clone(),
                    text,
                    modifiers,
                    pressed,
                    repeat: false,
                });
            }
        }
        Event::Text(text) => deliver(Input::Commit(text.into())),
        Event::Magnify { position, factor } => deliver(Input::Magnify { position, factor }),
        Event::Scroll(amount) => deliver(Input::Scroll(Scroll::Pixels([0., -amount as f32]))),
        Event::Semantic(request) => deliver(Input::Access(request)),
    }
    Ok(())
}

#[test]
fn keyboard_replay_keeps_modifiers_and_rejects_unknown_names() {
    let (key, modifiers) = replay_key("Ctrl+Shift+ArrowLeft").unwrap();
    assert_eq!(key, Key::Named(NamedKey::ArrowLeft));
    assert!(modifiers.control && modifiers.shift && !modifiers.meta);
    assert_eq!(replay_key("Meta+я").unwrap().0, Key::Character("я".into()));
    assert!(replay_key("Ctrl+Unknown").is_err());
    assert!(replay_key("Bad+F2").is_err());
}
