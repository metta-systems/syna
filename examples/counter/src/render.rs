//! Exercise the same synchronous CPU path on desktop and Vesper.
pub const SIZE: [u16; 2] = [super::widgets::WIDTH, super::widgets::HEIGHT];
use {
    super::widgets::{HEIGHT, WIDTH, replay_observed},
    core::time::Duration,
    syna_extract::Extractor,
    syna_scene::{Paint, Scene},
    syna_text::Text,
};

/// Fold each complete RGBA frame into the guest log in presentation order.
pub fn replay(sans: &[u8], tamil: &[u8]) -> u64 {
    replay_presented(sans, tamil, |_, _| {})
}

/// Present the full first frame and the bounding rectangle of changed
/// pixels thereafter. Damage is [left, top, width, height] in pixels.
pub fn replay_presented(
    sans: &[u8],
    tamil: &[u8],
    mut present: impl FnMut(&[[u8; 4]], [usize; 4]),
) -> u64 {
    start(sans, tamil, &mut present).0
}

/// Retain the same widget tree, focus, bindings and scene after the smoke replay.
pub struct LiveCounter {
    counter: super::widgets::Counter,
    extractor: Extractor,
    scene: Scene,
    pub next_deadline: Option<Duration>,
}

impl LiveCounter {
    /// Dispatch synchronized input or sample an animation at its deadline.
    /// Report the value on activation.
    pub fn dispatch(
        &mut self,
        now: Duration,
        events: &[syna_input::Event],
        mut present: impl FnMut(&[[u8; 4]], [usize; 4]),
    ) -> Option<u32> {
        if events.is_empty() && self.next_deadline.is_none_or(|deadline| now < deadline) {
            return None;
        }
        let ui = &mut self.counter.ui;
        let mut activated = None;
        for event in events {
            if let Some(syna_widgets::Action::Activate(button)) = ui.dispatch(event) {
                let value = if button == self.counter.add {
                    ui.world
                        .signal_value(self.counter.count)
                        .unwrap()
                        .saturating_add(1)
                } else {
                    0
                };
                ui.world.set_signal(self.counter.count, value).unwrap();
                activated = Some(value);
            }
        }
        let frame = ui.update(super::widgets::bounds(), now).unwrap();
        self.next_deadline = frame.next_deadline;
        if let Some(transaction) = self
            .extractor
            .extract(&ui.world, &ui.layout, &frame)
            .unwrap()
        {
            let damage = self.scene.apply(&transaction).unwrap();
            if let Some(region) = syna_render::damage_bounds(&damage, WIDTH, HEIGHT, 1.) {
                let image = syna_render::cpu_frame(&self.scene, WIDTH, HEIGHT);
                present(image.data_as_u8_slice().as_chunks::<4>().0, region);
            }
            self.extractor.retire_through(transaction.epoch);
        }
        activated
    }
}

pub fn start(
    sans: &[u8],
    tamil: &[u8],
    mut present: impl FnMut(&[[u8; 4]], [usize; 4]),
) -> (u64, LiveCounter) {
    let text = Text::new([sans.into(), tamil.into()], 128 * 1024).unwrap();
    let mut extractor = Extractor::default();
    let mut scene = Scene::default();
    let mut previous = alloc::vec::Vec::new();
    let mut signature = 0xcbf29ce484222325u64;
    let mut frames = 0;
    let mut idle = false;
    let (_, mut counter) = replay_observed(Some(text), |ui, frame| {
        let transaction = extractor.extract(&ui.world, &ui.layout, frame).unwrap();
        if frame.passes == [0; 7] {
            assert!(transaction.is_none());
            idle = true;
            return;
        }
        let transaction = transaction.unwrap();
        let damage = scene.apply(&transaction).unwrap();
        assert!(!damage.is_empty());
        assert!(scene.items().iter().any(|item| matches!(
            &item.visual.paint, Paint::Glyphs { glyphs, .. } if !glyphs.is_empty()
        )));
        let image = syna_render::cpu_frame(&scene, WIDTH, HEIGHT);
        let pixels = image.data_as_u8_slice().as_chunks::<4>().0;
        let mut ink = false;
        for (index, pixel) in pixels.iter().enumerate() {
            let x = (index % usize::from(WIDTH)) as f32;
            let y = (index / usize::from(WIDTH)) as f32;
            // The first line contains only the heading on a transparent surface.
            ink |= y < 20. && pixel[3] != 0;
            if previous.get(index).is_some_and(|prior| prior != pixel) {
                assert!(
                    damage.iter().any(|area| {
                        x + 1. > area.x
                            && x < area.x + area.size.width
                            && y + 1. > area.y
                            && y < area.y + area.size.height
                    }),
                    "pixel outside damage at {index}"
                );
            }
            signature =
                (signature ^ u64::from(u32::from_le_bytes(*pixel))).wrapping_mul(0x100000001b3);
        }
        assert!(ink);
        let region = if previous.is_empty() {
            [0, 0, WIDTH.into(), HEIGHT.into()]
        } else {
            syna_render::damage_bounds(&damage, WIDTH, HEIGHT, 1.).unwrap()
        };
        present(pixels, region);
        previous.clear();
        previous.extend_from_slice(pixels);
        extractor.retire_through(transaction.epoch);
        frames += 1;
    });
    assert_eq!(frames, 6);
    assert!(idle);
    counter.ui.reduced_motion = false;
    (
        signature,
        LiveCounter {
            counter,
            extractor,
            scene,
            next_deadline: None,
        },
    )
}

#[test]
fn raster_replay_is_deterministic() {
    let run = || {
        replay(
            include_bytes!("../../common/fonts/DejaVuSans.ttf"),
            include_bytes!("../../common/fonts/NotoSansTamil.ttf"),
        )
    };
    assert_eq!(run(), run());
}

#[test]
fn bounded_updates_reconstruct_each_frame() {
    let [width, height] = SIZE.map(usize::from);
    let mut surface = alloc::vec![[255; 4]; width * height];
    let mut frames = 0;
    replay_presented(
        include_bytes!("../../common/fonts/DejaVuSans.ttf"),
        include_bytes!("../../common/fonts/NotoSansTamil.ttf"),
        |pixels, [left, top, columns, rows]| {
            assert_eq!(columns * rows == width * height, frames == 0);
            for row in top..top + rows {
                let start = row * width + left;
                surface[start..start + columns].copy_from_slice(&pixels[start..start + columns]);
            }
            assert_eq!(surface, pixels);
            frames += 1;
        },
    );
    assert_eq!(frames, 6);
}

#[test]
fn live_counter_cancels_stale_presses_and_sleeps_when_idle() {
    use syna_input::{Button, Event, Input, Key, PointerChange};
    let (_, mut counter) = start(
        include_bytes!("../../common/fonts/DejaVuSans.ttf"),
        include_bytes!("../../common/fonts/NotoSansTamil.ttf"),
        |_, _| {},
    );
    let event = |input| Event {
        at: core::time::Duration::from_secs(1),
        modifiers: Default::default(),
        input,
    };
    let pointer = |change| {
        event(Input::Pointer {
            kind: Default::default(),
            id: 0,
            position: [70., 80.],
            change,
        })
    };
    let down = pointer(PointerChange::Down(Button::Primary));
    let up = pointer(PointerChange::Up(Button::Primary));
    let space = |pressed| {
        event(Input::Key {
            key: Key::Space,
            pressed,
            repeat: false,
        })
    };
    assert_eq!(
        counter.dispatch(Duration::ZERO, &[], |_, _| panic!("idle commit")),
        None
    );
    let mut dispatch = |events: &[Event]| counter.dispatch(events[0].at, events, |_, _| {});
    assert_eq!(dispatch(core::slice::from_ref(&down)), None);
    let reset = [event(Input::Focus(false)), event(Input::Focus(true))];
    assert_eq!(dispatch(&reset), None);
    assert_eq!(dispatch(core::slice::from_ref(&up)), None);
    assert_eq!(dispatch(&[down, up]), Some(1));
    assert_eq!(dispatch(&[space(true), space(false)]), Some(2));
    assert_eq!(dispatch(&[space(true)]), None);
    assert_eq!(dispatch(&reset), None);
    assert_eq!(dispatch(&[space(false)]), None);
}

#[test]
fn scheduled_button_frames_reconstruct_and_stop_after_release() {
    use syna_input::{Button, Event, Input, PointerChange};
    let mut surface = alloc::vec::Vec::new();
    let (_, mut counter) = start(
        include_bytes!("../../common/fonts/DejaVuSans.ttf"),
        include_bytes!("../../common/fonts/NotoSansTamil.ttf"),
        |pixels, _| {
            surface.clear();
            surface.extend_from_slice(pixels);
        },
    );
    let mut samples = alloc::vec::Vec::new();
    let mut present = |pixels: &[[u8; 4]], [left, top, columns, rows]: [usize; 4]| {
        let width = usize::from(WIDTH);
        assert!(columns * rows < pixels.len());
        for row in top..top + rows {
            let start = row * width + left;
            surface[start..start + columns].copy_from_slice(&pixels[start..start + columns]);
        }
        assert!(surface == pixels, "partial commit left stale pixels");
        samples.push(pixels[60 * width + 10]);
    };
    let pointer = |at, change| Event {
        at,
        modifiers: Default::default(),
        input: Input::Pointer {
            kind: Default::default(),
            id: 0,
            position: [70., 80.],
            change,
        },
    };
    let start = Duration::from_secs(1);
    let down = pointer(start, PointerChange::Down(Button::Primary));
    counter.dispatch(start, &[down], &mut present);
    let first = counter.next_deadline.expect("press starts motion");
    assert!(first > start);
    counter.dispatch(start, &[], |_, _| panic!("early wake"));
    counter.dispatch(first, &[], &mut present);
    let release = first + Duration::from_millis(1);
    let up = pointer(release, PointerChange::Up(Button::Primary));
    assert_eq!(counter.dispatch(release, &[up], &mut present), Some(1));
    let mut now = release;
    while let Some(next) = counter.next_deadline {
        assert!(next > now && next < start + Duration::from_secs(1));
        counter.dispatch(next, &[], &mut present);
        now = next;
    }
    samples.dedup();
    assert!(samples.len() >= 3, "missing intermediate button colors");
    counter.dispatch(now + Duration::from_secs(1), &[], |_, _| {
        panic!("idle commit")
    });
}
