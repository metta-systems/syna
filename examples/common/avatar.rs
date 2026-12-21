//! An application component. Its caller owns placement and animation scheduling.
use {
    core::time::Duration,
    syna::{
        animation::{Easing, Frame, Timing, Transition},
        edit::UnicodeSegmentation,
        prelude::*,
    },
};

#[derive(Clone, Copy, Debug)]
pub(super) struct Avatar {
    pub root: Entity,
    label: LabelHandle,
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
        let label = tile.label(ui, "");
        ui.world.set(label.0, TextStyle::SIZE, 18.).unwrap();

        let mut avatar = Self {
            root: tile.0,
            label,
            start,
            pause,
        };
        avatar.set_colors(ui, color, 0x142232ff);
        avatar.set_name(ui, name, start);
        avatar
    }

    pub fn set_colors(&self, ui: &mut Ui, background: u32, foreground: u32) {
        ui.world
            .set_style(
                self.root,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: None,
                    color: background,
                },
            )
            .unwrap();
        ui.world
            .set_style(self.label.0, TextStyle::COLOR, foreground)
            .unwrap();
    }

    pub fn set_name(&mut self, ui: &mut Ui, name: &str, now: Duration) {
        let initial = name.graphemes(true).next().unwrap_or("");
        if ui.world.resolve(self.label.0, Label::TEXT).unwrap().value != initial {
            ui.world
                .set(self.label.0, Label::TEXT, initial.into())
                .unwrap();
            self.restart(now);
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
