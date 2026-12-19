//! An application component. Its caller owns placement and animation scheduling.
use core::time::Duration;
use syna::{
    animation::{Easing, Frame, Timing, Transition},
    edit::UnicodeSegmentation,
    prelude::*,
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Avatar {
    pub root: Entity,
    start: Duration,
    pause: Duration,
}
impl Avatar {
    pub fn mount(
        ui: &mut Ui,
        parent: Container,
        name: &str,
        color: u32,
        start: Duration,
        pause: Duration,
    ) -> Self {
        let tile = parent.child(
            ui,
            Flex {
                align: Align::Center,
                justify: Justify::Center,
                ..Default::default()
            },
        );
        let initial = name.graphemes(true).next().unwrap_or("");
        let label = tile.label(ui, initial);
        ui.world
            .set(
                tile.0,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color,
                },
            )
            .unwrap();
        ui.world.set(label.0, TextStyle::SIZE, 18.).unwrap();
        ui.world.set(label.0, TextStyle::COLOR, 0x142232ff).unwrap();
        Self {
            root: tile.0,
            start,
            pause,
        }
    }
    pub fn restart(&mut self, now: Duration) {
        self.start = now;
    }
    pub fn update(self, ui: &mut Ui, frame: &mut Frame) {
        let progress = progress(frame, self.start, self.pause);
        // Two arcs with a smaller second hop.
        let phase = (progress * 2.).fract();
        let bounce = 4. * phase * (1. - phase);
        let travel = if progress < 0.5 { 12. } else { 6. };
        ui.world
            .set(self.root, PaintStyle::OFFSET, [0., travel * bounce])
            .unwrap();
        ui.world
            .set(self.root, PaintStyle::OPACITY, 1. - 0.35 * bounce)
            .unwrap();
    }
}

fn progress(frame: &mut Frame, start: Duration, pause: Duration) -> f32 {
    const MOTION: Duration = Duration::from_millis(720);
    let period = MOTION + pause;
    // Derive the cycle from elapsed time so missed frames never shift the beat.
    let elapsed = frame.now.saturating_sub(start);
    let phase = Duration::from_nanos((elapsed.as_nanos() % period.as_nanos()) as u64);
    let cycle = if frame.now < start {
        start
    } else if phase >= MOTION {
        frame.now + (period - phase)
    } else {
        frame.now - phase
    };
    let mut track = Transition::settled(0.);
    track.retarget(
        cycle,
        1.,
        Timing {
            duration: MOTION,
            easing: Easing::Linear,
            ..Default::default()
        },
    );
    frame.sample(&mut track)
}

#[test]
fn one_avatar_component_fits_flex_and_absolute_parents() {
    let mut ui = Ui::default();
    ui.layout.set_text(super::fonts(), 1.);
    let root = ui.row();
    let rail = root.child(&mut ui, Flex::default());
    let panel = root.child(&mut ui, Absolute::default());
    for parent in [rail, panel] {
        ui.world
            .set(parent.0, Attached::<FlexItem>::VALUE, FlexItem::fixed(100.))
            .unwrap();
    }
    let first = Avatar::mount(
        &mut ui,
        rail,
        "Mira",
        0xffb392ff,
        Duration::ZERO,
        Duration::ZERO,
    );
    let second = Avatar::mount(
        &mut ui,
        panel,
        "👩‍💻 Ada",
        0x72ddceff,
        Duration::from_secs(1),
        Duration::ZERO,
    );
    ui.world
        .set(
            first.root,
            Attached::<FlexItem>::VALUE,
            FlexItem::fixed(36.),
        )
        .unwrap();
    ui.world
        .set(
            second.root,
            Attached::<AbsolutePlacement>::VALUE,
            AbsolutePlacement {
                left: Some(12.),
                top: Some(8.),
                width: Some(36.),
                height: Some(36.),
                ..Default::default()
            },
        )
        .unwrap();
    let bounds = Rect {
        size: Size {
            width: 200.,
            height: 100.,
        },
        ..Default::default()
    };
    let mut frame = Frame::new(Duration::from_millis(180), false);
    first.update(&mut ui, &mut frame);
    second.update(&mut ui, &mut frame);
    ui.update_frame(bounds, frame).unwrap();
    assert_eq!(
        ui.world
            .resolve(first.root, PaintStyle::OFFSET)
            .unwrap()
            .value,
        [0., 12.]
    );
    assert_eq!(
        ui.world
            .resolve(second.root, PaintStyle::OFFSET)
            .unwrap()
            .value,
        [0., 0.]
    );
    let initial = ui.world.children(second.root).next().unwrap();
    assert_eq!(ui.semantics(initial).unwrap().name, "👩‍💻");
    let position = ui.layout.geometry(second.root).unwrap().0;
    assert_eq!((position.x, position.y), (112., 8.));
    ui.world.despawn(rail.0);
    let mut frame = Frame::new(Duration::from_millis(1180), false);
    second.update(&mut ui, &mut frame);
    ui.update_frame(bounds, frame).unwrap();
    assert!(!ui.world.contains(first.root));
    assert_eq!(
        ui.world
            .resolve(second.root, PaintStyle::OFFSET)
            .unwrap()
            .value,
        [0., 12.]
    );
}
