use {
    crate::keyboard,
    syna_host::{Event, Modifiers, Scroll},
    syna_input::{Button, PointerChange},
    winit::event::{Ime, MouseButton, MouseScrollDelta, WindowEvent},
};

#[derive(Default)]
pub(super) struct Input {
    cursor: [f32; 2],
    modifiers: Modifiers,
}

impl Input {
    pub fn translate(&mut self, event: WindowEvent, scale: f64) -> Option<Event> {
        let pointer = |position, change| Event::Pointer {
            position,
            change,
            modifiers: self.modifiers,
        };
        Some(match event {
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.modifiers = Modifiers::default();
                }
                Event::Focus(focused)
            }
            WindowEvent::ModifiersChanged(state) => {
                self.modifiers = keyboard::modifiers(state.state());
                return None;
            }
            WindowEvent::KeyboardInput { event, .. } => Event::Key {
                key: keyboard::logical_key(&event.logical_key),
                text: event.text.map(|text| text.to_string()),
                modifiers: self.modifiers,
                pressed: event.state.is_pressed(),
                repeat: event.repeat,
            },
            WindowEvent::Ime(event) => match event {
                Ime::Preedit(text, range) => Event::Preedit(text, range),
                Ime::Commit(text) => Event::Commit(text),
                Ime::Disabled => Event::CancelIme,
                Ime::Enabled => return None,
            },
            WindowEvent::MouseWheel { delta, .. } => Event::Scroll(match delta {
                MouseScrollDelta::LineDelta(horizontal, vertical) => {
                    Scroll::Lines([horizontal, vertical])
                }
                MouseScrollDelta::PixelDelta(position) => {
                    Scroll::Pixels(position.to_logical::<f32>(scale).into())
                }
            }),
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position.to_logical::<f32>(scale).into();
                pointer(self.cursor, PointerChange::Move)
            }
            WindowEvent::MouseInput { button, state, .. } => {
                let button = match button {
                    MouseButton::Left => Button::Primary,
                    MouseButton::Right => Button::Secondary,
                    MouseButton::Middle => Button::Middle,
                    MouseButton::Back => Button::Other(4),
                    MouseButton::Forward => Button::Other(5),
                    MouseButton::Other(id) => Button::Other(id),
                };
                pointer(
                    self.cursor,
                    if state.is_pressed() {
                        PointerChange::Down(button)
                    } else {
                        PointerChange::Up(button)
                    },
                )
            }
            _ => return None,
        })
    }
}
