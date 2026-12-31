pub use web_sys::HtmlCanvasElement;
use {
    core::{marker::PhantomData, time::Duration},
    serde::{Serialize, de::DeserializeOwned},
    syna_a11y_web::InputEvent,
    syna_core::Size,
    syna_host::{
        Application, Event, Key, MemoryClipboard, Modifiers, NamedKey, Scroll, Viewport, Window,
    },
    syna_input::{Button, PenData, PenTool, PointerChange, PointerKind},
    syna_scene::Scene,
    wasm_bindgen::{Clamped, prelude::*},
    web_sys::{KeyboardEvent, PointerEvent, WheelEvent},
};

type SendMessage = dyn Fn(String) -> Result<(), JsValue>;
type Callback =
    dyn FnMut(Option<web_sys::Event>, f64, f64, f64, f64, Option<String>) -> Result<f64, JsValue>;

#[wasm_bindgen(module = "/src/canvas.js")]
extern "C" {
    fn allocate() -> u32;
    fn coalesced(event: &PointerEvent) -> js_sys::Array;
    #[wasm_bindgen(js_name = contactWidth)]
    fn contact_width(event: &PointerEvent) -> f32;
    #[wasm_bindgen(js_name = contactHeight)]
    fn contact_height(event: &PointerEvent) -> f32;
    #[wasm_bindgen(catch)]
    fn attach(
        id: u32,
        canvas: HtmlCanvasElement,
        callback: &Closure<Callback>,
    ) -> Result<(), JsValue>;
    fn detach(id: u32);
    fn wake(id: u32);
    fn post(id: u32, payload: &str);
    #[wasm_bindgen(catch)]
    fn present(id: u32, width: u16, height: u16, pixels: Clamped<&[u8]>) -> Result<(), JsValue>;
}

/// Keep this handle while the canvas is mounted. Call free() from JavaScript to unmount.
#[wasm_bindgen]
pub struct Mount {
    id: u32,
    _callback: Closure<Callback>,
    sender: Option<Box<SendMessage>>,
}

#[wasm_bindgen]
impl Mount {
    /// Queue a JSON-compatible application message in the portable looper.
    pub fn send(&self, message: JsValue) -> Result<(), JsValue> {
        let sender = self
            .sender
            .as_ref()
            .ok_or("This mount has no message bridge")?;
        let json = js_sys::JSON::stringify(&message)?
            .as_string()
            .ok_or("Invalid message")?;
        sender(json)
    }
}

/// Typed outbound channel scoped to one live canvas.
pub struct Sender<T> {
    id: u32,
    message: PhantomData<fn(T)>,
}

impl<T: Serialize> Sender<T> {
    pub fn emit(&self, message: T) -> Result<(), serde_json::Error> {
        post(self.id, &serde_json::to_string(&message)?);
        Ok(())
    }
}

/// Expose only the wire commands explicitly convertible to application messages.
pub fn mount_with_messages<A, In, Out>(
    canvas: HtmlCanvasElement,
    build: impl FnOnce(Sender<Out>) -> A,
) -> Result<Mount, JsValue>
where
    A: Application + 'static,
    In: DeserializeOwned + Into<A::Message>,
    Out: Serialize,
{
    let id = allocate();
    let app = build(Sender {
        id,
        message: PhantomData,
    });
    let window = Window::new(app, move || wake(id));
    let address = window.messenger();
    let mut mount = attach_window(canvas, id, window)?;
    mount.sender = Some(Box::new(move |json| {
        let command: In =
            serde_json::from_str(&json).map_err(|error| JsValue::from_str(&error.to_string()))?;
        address
            .send(command.into())
            .map_err(|_| JsValue::from_str("Application queue full or closed"))
    }));
    Ok(mount)
}

impl Drop for Mount {
    fn drop(&mut self) {
        detach(self.id);
    }
}

/// Mount one application on a CSS-sized, focusable canvas.
pub fn mount(
    app_canvas: HtmlCanvasElement,
    app: impl Application + 'static,
) -> Result<Mount, JsValue> {
    let id = allocate();
    attach_window(app_canvas, id, Window::new(app, move || wake(id)))
}

fn attach_window<A: Application + 'static>(
    app_canvas: HtmlCanvasElement,
    id: u32,
    mut window: Window<A>,
) -> Result<Mount, JsValue> {
    let canvas = app_canvas.clone();
    let mut semantics = syna_a11y_web::Window::default();
    let mut clipboard = MemoryClipboard::default();
    let mut scene = Scene::default();
    let mut animating = false;
    let callback = Closure::<Callback>::new(
        move |event: Option<web_sys::Event>,
              width: f64,
              height: f64,
              scale: f64,
              milliseconds: f64,
              payload: Option<String>| {
            let now = Duration::from_secs_f64(milliseconds / 1000.);
            if event.as_ref().is_some_and(|event| event.type_() == "close") {
                syna_a11y_web::clear(&canvas);
                window.event(Event::Closing, now, &mut clipboard);
                return Ok(-1.);
            }
            let [pixel_width, pixel_height] = super::pixels(width, height, scale)?;
            window.event(
                Event::Viewport(Viewport {
                    size: Size {
                        width: width as f32,
                        height: height as f32,
                    },
                    scale,
                }),
                now,
                &mut clipboard,
            );
            let frame_requested = event.is_none() && payload.is_none();
            if let Some(payload) = payload {
                if let Some(input) =
                    syna_a11y_web::input(&semantics, &window.app.ui().world, &payload)
                {
                    let event = match input {
                        InputEvent::Access(request) => Event::Access(request),
                        InputEvent::Preedit(text) => Event::Preedit(text, None),
                        InputEvent::Commit(text) => Event::Commit(text),
                        InputEvent::Cancel => Event::CancelIme,
                    };
                    window.event(event, now, &mut clipboard);
                }
            } else if let Some(event) = event.as_ref() {
                if let Some(pointer) = event.dyn_ref::<PointerEvent>() {
                    deliver_pointer(pointer, now, |input, at| {
                        window.event(input, at, &mut clipboard)
                    });
                } else if let Some(input) = translate(event) {
                    window.event(input, now, &mut clipboard);
                }
            }
            if frame_requested && window.visible() && !window.closing() {
                window.dispatch(now, &mut clipboard);
                let update = window.due(now);
                if update || animating {
                    if update
                        && let Some(transaction) = window.frame(now, &mut clipboard).transaction
                    {
                        scene.apply(&transaction).map_err(|error| {
                            JsValue::from_str(&format!("scene update failed: {error:?}"))
                        })?;
                        window.app.extractor().retire_through(scene.epoch);
                    }
                    let sample = scene.sample(now);
                    animating = sample.is_some();
                    let frame = sample.as_ref().map_or(&scene, |(frame, _)| frame);
                    paint(id, frame, pixel_width, pixel_height, scale as f32)?;
                    if let Some(presentation) = window.app.presentation() {
                        presentation.publish(frame);
                        presentation.acknowledge();
                    }
                    if update {
                        window.app.semantics(&mut semantics);
                        syna_a11y_web::project(&canvas, &syna_a11y_web::batch(&semantics));
                    }
                    window.event(Event::Presented(scene.epoch), now, &mut clipboard);
                }
            }
            Ok(if window.closing() {
                -1.
            } else if !window.visible() {
                f64::INFINITY
            } else if animating || window.pending() || window.due(now) {
                0.
            } else {
                window
                    .deadline()
                    .map_or(f64::INFINITY, |time| time.as_secs_f64() * 1000.)
            })
        },
    );
    attach(id, app_canvas, &callback)?;
    Ok(Mount {
        id,
        _callback: callback,
        sender: None,
    })
}

fn paint(id: u32, frame: &Scene, width: u16, height: u16, scale: f32) -> Result<(), JsValue> {
    let mut image = syna_render::cpu_frame_scaled(frame, width, height, scale);
    let pixels = image.data_as_u8_slice_mut();
    super::straight_alpha(pixels);
    present(id, width, height, Clamped(pixels))
}

fn deliver_pointer(
    pointer: &PointerEvent,
    now: Duration,
    mut deliver: impl FnMut(Event, Duration),
) {
    let kind = pointer.type_();
    let position = [pointer.offset_x() as f32, pointer.offset_y() as f32];
    if kind == "pointermove" {
        let samples = coalesced(pointer);
        if samples.length() != 0 {
            // Coalesced events need not have a target. Use the dispatched
            // event's canvas origin and preserve its delivery time.
            let origin = [
                pointer.client_x() as f32 - position[0],
                pointer.client_y() as f32 - position[1],
            ];
            let mut last = Duration::ZERO;
            for sample in samples.iter() {
                let sample: PointerEvent = sample.unchecked_into();
                let age = (pointer.time_stamp() - sample.time_stamp()).max(0.);
                let at = now
                    .saturating_sub(Duration::from_secs_f64(age / 1000.))
                    .max(last);
                last = at;
                let local = [
                    sample.client_x() as f32 - origin[0],
                    sample.client_y() as f32 - origin[1],
                ];
                deliver(pointer_input(&sample, &kind, local), at);
            }
            return;
        }
    }
    deliver(pointer_input(pointer, &kind, position), now);
}

fn pointer_input(pointer: &PointerEvent, kind: &str, position: [f32; 2]) -> Event {
    let contact = || Some([contact_width(pointer), contact_height(pointer)]);
    let device = match pointer.pointer_type().as_str() {
        "mouse" => PointerKind::Mouse,
        "touch" => PointerKind::Touch {
            contact: contact(),
            pressure: Some(pointer.pressure()),
        },
        "pen" => PointerKind::Pen(PenData {
            contact: contact(),
            tool: if pointer.button() == 5 || pointer.buttons() & 32 != 0 {
                PenTool::Eraser
            } else {
                PenTool::Pen
            },
            pressure: Some(pointer.pressure()),
            tilt: Some([pointer.tilt_x() as f32, pointer.tilt_y() as f32]),
            twist: Some(pointer.twist() as f32),
            tangential_pressure: Some(pointer.tangential_pressure()),
            distance: None,
        }),
        _ => PointerKind::Unknown,
    };
    let id = if device == PointerKind::Mouse {
        0
    } else {
        u64::from(pointer.pointer_id() as u32) + 1
    };
    let button = match pointer.button() {
        5 if matches!(device, PointerKind::Pen(_)) => Button::Primary,
        0 => Button::Primary,
        1 => Button::Middle,
        2 => Button::Secondary,
        other => Button::Other(other as u16),
    };
    Event::Pointer {
        id,
        kind: device,
        position,
        change: match kind {
            "pointerdown" => PointerChange::Down(button),
            "pointerup" => PointerChange::Up(button),
            "pointermove" => PointerChange::Move,
            _ => PointerChange::Cancel,
        },
        modifiers: Modifiers {
            shift: pointer.shift_key(),
            control: pointer.ctrl_key(),
            alt: pointer.alt_key(),
            meta: pointer.meta_key(),
        },
    }
}

fn translate(event: &web_sys::Event) -> Option<Event> {
    let kind = event.type_();
    if let Some(wheel) = event.dyn_ref::<WheelEvent>() {
        if wheel.ctrl_key() {
            return None; // Leave browser zoom gestures alone.
        }
        let delta = [-wheel.delta_x() as f32, -wheel.delta_y() as f32];
        return Some(Event::Scroll(match wheel.delta_mode() {
            WheelEvent::DOM_DELTA_LINE => Scroll::Lines(delta),
            WheelEvent::DOM_DELTA_PAGE => {
                let canvas = wheel.target()?.dyn_into::<HtmlCanvasElement>().ok()?;
                Scroll::Pixels([
                    delta[0] * canvas.client_width() as f32,
                    delta[1] * canvas.client_height() as f32,
                ])
            }
            _ => Scroll::Pixels(delta),
        }));
    }
    if let Some(keyboard) = event.dyn_ref::<KeyboardEvent>() {
        let name = keyboard.key();
        let pressed = kind == "keydown";
        let modifiers = Modifiers {
            shift: keyboard.shift_key(),
            control: keyboard.ctrl_key(),
            alt: keyboard.alt_key(),
            meta: keyboard.meta_key(),
        };
        let character = name.chars().count() == 1;
        let key = match NamedKey::from_name(&name) {
            Some(named) => Key::Named(named),
            None if character => Key::Character(name.clone()),
            None => Key::Other,
        };
        return Some(Event::Key {
            key,
            text: (pressed && character && !modifiers.meta && !modifiers.control).then_some(name),
            modifiers,
            pressed,
            repeat: keyboard.repeat(),
        });
    }
    match kind.as_str() {
        "focus" => Some(Event::Focus(true)),
        "blur" => Some(Event::Focus(false)),
        _ => None,
    }
}
