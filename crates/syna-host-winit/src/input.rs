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
            WindowEvent::PinchGesture { delta, .. } if delta.is_finite() => Event::Magnify {
                position: self.cursor,
                factor: delta.clamp(-2., 2.).exp(),
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let scroll = match delta {
                    MouseScrollDelta::LineDelta(horizontal, vertical) => {
                        Scroll::Lines([horizontal, vertical])
                    }
                    MouseScrollDelta::PixelDelta(position) => {
                        Scroll::Pixels(position.to_logical::<f32>(scale).into())
                    }
                };
                if self.modifiers.control || self.modifiers.meta {
                    let amount = match scroll {
                        Scroll::Lines([_, vertical]) => vertical / 8.,
                        Scroll::Pixels([_, vertical]) => vertical / 320.,
                    };
                    Event::Magnify {
                        position: self.cursor,
                        factor: f64::from(amount.clamp(-2., 2.)).exp(),
                    }
                } else {
                    Event::Scroll(scroll)
                }
            }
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

#[test]
fn pinch_and_modified_wheel_use_logical_cursor() {
    use winit::{
        dpi::PhysicalPosition,
        event::{DeviceId, TouchPhase},
    };
    let mut input = Input::default();
    let device_id = DeviceId::dummy();
    input.translate(
        WindowEvent::CursorMoved {
            device_id,
            position: PhysicalPosition::new(120., 80.),
        },
        2.,
    );
    let pinch = WindowEvent::PinchGesture {
        device_id,
        delta: -0.2,
        phase: TouchPhase::Moved,
    };
    assert!(
        matches!(input.translate(pinch,2.),Some(Event::Magnify{position:[60.,40.],factor}) if factor>0. && factor<1.)
    );
    let wheel = WindowEvent::MouseWheel {
        device_id,
        delta: MouseScrollDelta::LineDelta(0., 1.),
        phase: TouchPhase::Moved,
    };
    assert!(matches!(
        input.translate(wheel.clone(), 2.),
        Some(Event::Scroll(_))
    ));
    input.modifiers.control = true;
    assert!(
        matches!(input.translate(wheel,2.),Some(Event::Magnify{position:[60.,40.],factor}) if factor>1.)
    );
}
