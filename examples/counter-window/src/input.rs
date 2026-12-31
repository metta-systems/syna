use {
    core::time::Duration,
    syna::input::{Button, Event, Input, Key, Modifiers, PointerChange},
    winit::{
        dpi::PhysicalPosition,
        event::{MouseButton, TouchPhase, WindowEvent},
        keyboard::{Key as HostKey, NamedKey},
    },
};

#[derive(Default)]
pub struct HostInput {
    cursor: Option<PhysicalPosition<f64>>,
    modifiers: Modifiers,
}

fn point(position: PhysicalPosition<f64>, scale: f64) -> [f32; 2] {
    let logical = position.to_logical::<f64>(scale);
    [logical.x as f32, logical.y as f32]
}

impl HostInput {
    pub fn translate(&mut self, event: &WindowEvent, scale: f64, at: Duration) -> Option<Event> {
        let input = match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some(*position);
                Input::Pointer {
                    kind: Default::default(),
                    id: 0,
                    position: point(*position, scale),
                    change: PointerChange::Move,
                }
            }
            WindowEvent::CursorLeft { .. } => Input::Pointer {
                kind: Default::default(),
                id: 0,
                position: point(self.cursor.take()?, scale),
                change: PointerChange::Cancel,
            },
            WindowEvent::MouseInput { button, state, .. } => {
                let button = match button {
                    MouseButton::Left => Button::Primary,
                    MouseButton::Right => Button::Secondary,
                    MouseButton::Middle => Button::Middle,
                    MouseButton::Back => Button::Other(4),
                    MouseButton::Forward => Button::Other(5),
                    MouseButton::Other(code) => Button::Other(*code),
                };
                Input::Pointer {
                    kind: Default::default(),
                    id: 0,
                    position: point(self.cursor?, scale),
                    change: if state.is_pressed() {
                        PointerChange::Down(button)
                    } else {
                        PointerChange::Up(button)
                    },
                }
            }
            WindowEvent::Touch(touch) => Input::Pointer {
                kind: syna::input::PointerKind::Touch {
                    contact: None,
                    pressure: touch.force.map(|force| force.normalized() as f32),
                },
                id: touch.id.checked_add(1)?,
                position: point(touch.location, scale),
                change: match touch.phase {
                    TouchPhase::Started => PointerChange::Down(Button::Primary),
                    TouchPhase::Moved => PointerChange::Move,
                    TouchPhase::Ended => PointerChange::Up(Button::Primary),
                    TouchPhase::Cancelled => PointerChange::Cancel,
                },
            },
            WindowEvent::ModifiersChanged(modifiers) => {
                let state = modifiers.state();
                self.modifiers = Modifiers {
                    shift: state.shift_key(),
                    alt: state.alt_key(),
                    control: state.control_key(),
                    meta: state.super_key(),
                };
                Input::Modifiers
            }
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.modifiers = Modifiers::default();
                }
                Input::Focus(*focused)
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let key = match &event.logical_key {
                    HostKey::Named(NamedKey::Tab) => Key::Tab,
                    HostKey::Named(NamedKey::Space) => Key::Space,
                    HostKey::Named(NamedKey::Enter) => Key::Enter,
                    HostKey::Named(NamedKey::Escape) => Key::Escape,
                    HostKey::Character(text) => Key::Character(text.to_string()),
                    _ => Key::Other,
                };
                Input::Key {
                    key,
                    pressed: event.state.is_pressed(),
                    repeat: event.repeat,
                }
            }
            _ => return None,
        };
        Some(Event {
            at,
            modifiers: self.modifiers,
            input,
        })
    }
}

/// Physical pointer samples and expected counts shared by headless and window replay.
#[cfg(test)]
pub fn trace(scale: f64) -> Vec<(Event, u64)> {
    use PointerChange::*;
    let down = Down(Button::Primary);
    let up = Up(Button::Primary);
    let pointer = |x, y, change| Input::Pointer {
        kind: Default::default(),
        id: 0,
        position: point(PhysicalPosition::new(x * scale, y * scale), scale),
        change,
    };
    let space = |pressed, repeat| Input::Key {
        key: Key::Space,
        pressed,
        repeat,
    };
    [
        (Input::Focus(true), 0),
        (pointer(10., 10., down), 0),
        (pointer(10., 10., up), 0),
        (pointer(208., 173., down), 0),
        (pointer(10., 10., Move), 0),
        (pointer(10., 10., up), 0),
        (pointer(208., 173., down), 0),
        (pointer(208., 173., up), 1),
        (space(true, false), 1),
        (space(true, true), 1),
        (space(false, false), 2),
        (pointer(208., 173., down), 2),
        (Input::Focus(false), 2),
        (pointer(208., 173., up), 2),
        (Input::Focus(true), 2),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (input, count))| {
        (
            Event {
                at: Duration::from_millis(index as u64 * 10),
                modifiers: Modifiers::default(),
                input,
            },
            count,
        )
    })
    .collect()
}

pub fn widget_trace(scale: f64) -> Vec<(Event, u64)> {
    use PointerChange::*;
    let pointer = |x, y, change| Input::Pointer {
        kind: Default::default(),
        id: 0,
        position: point(PhysicalPosition::new(x * scale, y * scale), scale),
        change,
    };
    let down = Down(Button::Primary);
    let up = Up(Button::Primary);
    let key = |key, pressed, repeat| Input::Key {
        key,
        pressed,
        repeat,
    };
    [
        (Input::Focus(true), 0),
        (pointer(400., 225., down), 0),
        (pointer(400., 225., up), 0),
        (pointer(210., 225., Move), 0),
        (pointer(210., 225., down), 0),
        (pointer(10., 10., Move), 0),
        (pointer(10., 10., up), 0),
        (pointer(210., 225., down), 0),
        (pointer(210., 225., Cancel), 0),
        (pointer(210., 225., down), 0),
        (pointer(210., 225., up), 1),
        (key(Key::Space, true, false), 1),
        (key(Key::Space, true, true), 1),
        (key(Key::Space, false, false), 2),
        (key(Key::Tab, true, false), 2),
        (key(Key::Tab, false, false), 2),
        (key(Key::Enter, true, false), 2),
        (key(Key::Enter, false, false), 0),
        (pointer(210., 225., down), 0),
        (Input::Focus(false), 0),
        (pointer(210., 225., up), 0),
        (Input::Focus(true), 0),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (input, count))| {
        (
            Event {
                at: Duration::from_millis(index as u64 * 10),
                modifiers: Default::default(),
                input,
            },
            count,
        )
    })
    .collect()
}
