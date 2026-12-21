use {
    crate::{LabelHandle, Ui},
    syna_animation::{Frame, Rgba, Timing, Transition},
    syna_core::{Component, Entity, PaintStyle, World},
};

#[derive(Clone, Copy, Debug)]
pub(crate) struct ButtonMotion {
    fill: Transition<Rgba>,
    offset: Transition<[f32; 2]>,
}

impl Component for ButtonMotion {}

impl ButtonMotion {
    pub fn active(&self) -> bool {
        self.fill.is_active() || self.offset.is_active()
    }

    pub fn translate(
        world: &mut World,
        entity: Entity,
        distance: f32,
        timing: Timing,
        frame: &mut Frame,
    ) {
        let Some(mut motion) = world.get::<Self>(entity).copied() else {
            if distance != 0. {
                world
                    .set_style(entity, PaintStyle::OFFSET, [0., distance])
                    .unwrap();
            }
            return;
        };
        let destination = [0., distance];
        if timing.duration.is_zero() {
            motion.offset = Transition::settled(destination);
        } else {
            motion.offset.retarget(frame.now, destination, timing);
        }
        let offset = frame.sample(&mut motion.offset);
        if offset != [0., 0.] || world.resolve(entity, PaintStyle::OFFSET).is_some() {
            world.set_style(entity, PaintStyle::OFFSET, offset).unwrap();
        }
        world.insert(entity, motion).unwrap();
    }

    pub fn color(
        world: &mut World,
        entity: Entity,
        target: u32,
        timing: Timing,
        frame: &mut Frame,
    ) -> u32 {
        let mut motion = world.get::<Self>(entity).copied().unwrap_or(Self {
            fill: Transition::settled(Rgba(target)),
            offset: Transition::settled(
                world
                    .resolve(entity, PaintStyle::OFFSET)
                    .map_or([0., 0.], |value| value.value),
            ),
        });
        if timing.duration.is_zero() {
            motion.fill = Transition::settled(Rgba(target))
        } else {
            motion.fill.retarget(frame.now, Rgba(target), timing);
        }
        let color = frame.sample(&mut motion.fill);
        world.insert(entity, motion).unwrap();
        color.0
    }
}

#[derive(Clone, Copy, Debug)]
struct Reveal {
    initialized: bool,
    progress: Transition<f32>,
}

impl Component for Reveal {}

impl LabelHandle {
    /// Fade in changed text and move it up to its resting baseline.
    pub fn reveal_on_change(self, ui: &mut Ui) {
        ui.dirty.push(self.0);
        ui.world
            .insert(
                self.0,
                Reveal {
                    initialized: false,
                    progress: Transition::settled(1.),
                },
            )
            .unwrap();
    }
}

impl Ui {
    pub(crate) fn sample_label(&mut self, entity: Entity, frame: &mut Frame) -> bool {
        let Some(mut reveal) = self.world.get::<Reveal>(entity).copied() else {
            return false;
        };
        let Some(label) = self.layout.label(entity) else {
            return false;
        };
        self.widget_visits += 1;
        let changed = self
            .semantics(entity)
            .is_some_and(|previous| previous.name != label.accessible_name);
        if reveal.initialized && changed && reveal.progress.value(frame.now) == 1. {
            reveal.progress = Transition::settled(0.);
            reveal.progress.retarget(frame.now, 1., Timing::millis(180));
        }
        reveal.initialized = true;
        let progress = frame.sample(&mut reveal.progress);
        self.world
            .set(entity, PaintStyle::OPACITY, 0.25 + 0.75 * progress)
            .unwrap();
        self.world
            .set(entity, PaintStyle::OFFSET, [0., 5. * (1. - progress)])
            .unwrap();
        self.world.insert(entity, reveal).unwrap();
        reveal.progress.is_active()
    }
}
