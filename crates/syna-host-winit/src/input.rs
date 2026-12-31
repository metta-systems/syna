use {
    crate::keyboard,
    syna_host::{Event, Modifiers, Scroll},
    syna_input::{Button, PointerChange, PointerKind},
    winit::event::{Ime, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
};

// winit clears its own marked string on disable, but the input context can
// still apply a pending accent to the next field's first keystroke.
#[cfg(target_os = "macos")]
pub(super) fn discard_marked_text(window: &winit::window::Window) {
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let Ok(handle) = window.window_handle() else {
        return;
    };
    let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
        return;
    };
    // SAFETY: winit supplies the live NSView on the main event thread.
    // The borrowed window handle outlives the input context lookup.
    let view = unsafe { appkit.ns_view.cast::<objc2_app_kit::NSView>().as_ref() };
    if let Some(context) = view.inputContext() {
        context.discardMarkedText();
    }
}

#[derive(Default)]
pub(super) struct Input {
    cursor: [f32; 2],
    primary_down: bool,
    modifiers: Modifiers,
}

impl Input {
    pub fn translate(&mut self, event: WindowEvent, scale: f64) -> Option<Event> {
        let pointer = |position, change| Event::Pointer {
            id: 0,
            kind: Default::default(),
            position,
            change,
            modifiers: self.modifiers,
        };
        Some(match event {
            WindowEvent::Focused(focused) => {
                if !focused {
                    self.modifiers = Modifiers::default();
                    self.primary_down = false;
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
            // Leaving the window ends hover, but a captured drag can return.
            WindowEvent::CursorLeft { .. } if !self.primary_down => {
                pointer(self.cursor, PointerChange::Cancel)
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = position.to_logical::<f32>(scale).into();
                pointer(self.cursor, PointerChange::Move)
            }
            WindowEvent::Touch(touch) => Event::Pointer {
                id: touch.id.checked_add(1)?,
                kind: PointerKind::Touch {
                    contact: None,
                    pressure: touch
                        .force
                        .map(|force| force.normalized() as f32)
                        .filter(|value| value.is_finite())
                        .map(|value| value.clamp(0., 1.)),
                },
                position: touch.location.to_logical::<f32>(scale).into(),
                change: match touch.phase {
                    TouchPhase::Started => PointerChange::Down(Button::Primary),
                    TouchPhase::Moved => PointerChange::Move,
                    TouchPhase::Ended => PointerChange::Up(Button::Primary),
                    TouchPhase::Cancelled => PointerChange::Cancel,
                },
                modifiers: self.modifiers,
            },
            WindowEvent::MouseInput { button, state, .. } => {
                let button = match button {
                    MouseButton::Left => Button::Primary,
                    MouseButton::Right => Button::Secondary,
                    MouseButton::Middle => Button::Middle,
                    MouseButton::Back => Button::Other(4),
                    MouseButton::Forward => Button::Other(5),
                    MouseButton::Other(id) => Button::Other(id),
                };
                if button == Button::Primary {
                    self.primary_down = state.is_pressed();
                }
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

#[test]
fn cursor_exit_ends_hover_but_preserves_a_drag() {
    let device_id = winit::event::DeviceId::dummy();
    let mut input = Input::default();
    let leave = WindowEvent::CursorLeft { device_id };
    assert!(matches!(
        input.translate(leave.clone(), 1.),
        Some(Event::Pointer {
            change: PointerChange::Cancel,
            ..
        })
    ));
    input.translate(
        WindowEvent::MouseInput {
            device_id,
            state: winit::event::ElementState::Pressed,
            button: MouseButton::Left,
        },
        1.,
    );
    assert!(input.translate(leave, 1.).is_none());
}

pub(super) fn resize_edge(
    [x, y]: [f32; 2],
    [width, height]: [f32; 2],
) -> Option<winit::window::ResizeDirection> {
    use winit::window::ResizeDirection::*;
    let edge = |v: f32, span: f32| {
        if v < 4. {
            -1
        } else if v >= span - 4. {
            1
        } else {
            0
        }
    };
    Some(match (edge(x, width), edge(y, height)) {
        (-1, -1) => NorthWest,
        (0, -1) => North,
        (1, -1) => NorthEast,
        (-1, 0) => West,
        (1, 0) => East,
        (-1, 1) => SouthWest,
        (0, 1) => South,
        (1, 1) => SouthEast,
        _ => return None,
    })
}

#[test]
fn client_resize_border_leaves_controls_clickable() {
    use winit::window::ResizeDirection::*;
    assert_eq!(resize_edge([1., 2.], [500., 620.]), Some(NorthWest));
    assert_eq!(resize_edge([499., 618.], [500., 620.]), Some(SouthEast));
    assert_eq!(resize_edge([480., 22.], [500., 620.]), None);
}

#[test]
fn touch_preserves_separate_contacts_force_and_logical_coordinates() {
    use winit::{
        dpi::PhysicalPosition,
        event::{DeviceId, Force, Touch},
    };
    let mut input = Input::default();
    for (id, phase, change) in [
        (0, TouchPhase::Started, PointerChange::Down(Button::Primary)),
        (1, TouchPhase::Started, PointerChange::Down(Button::Primary)),
        (0, TouchPhase::Moved, PointerChange::Move),
        (0, TouchPhase::Cancelled, PointerChange::Cancel),
        (1, TouchPhase::Ended, PointerChange::Up(Button::Primary)),
    ] {
        let sample = WindowEvent::Touch(Touch {
            device_id: DeviceId::dummy(),
            phase,
            location: PhysicalPosition::new(50., 80.),
            force: Some(Force::Normalized(0.25)),
            id,
        });
        assert!(matches!(input.translate(sample,2.), Some(Event::Pointer{
            id: contact,kind:PointerKind::Touch {pressure:Some(0.25),contact:None},position:[25.,40.],
            change: actual,..}) if contact==id+1 && actual==change));
    }
}
