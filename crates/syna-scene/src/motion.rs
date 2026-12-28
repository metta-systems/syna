use {
    super::{Error, Paint, Rect, Scene, Visual, VisualId},
    alloc::{sync::Arc, vec::Vec},
    core::time::Duration,
    syna_animation::{Frame, Interpolate, Rgba, Timing, Track},
};

/// Property declarations are observed on target changes, after style and binding resolution.
#[derive(Clone, Copy, Default, Debug)]
pub struct Animate {
    pub offset: Option<Timing>,
    pub color: Option<Timing>,
    pub opacity: Option<Timing>,
}

/// Immutable, recoverable renderer state. Each endpoint must match the model.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Motion {
    pub offset: Option<Track<[f32; 2]>>,
    pub color: Option<Track<Rgba>>,
    pub opacity: Option<Track<f32>>,
}

fn opacity(visual: &Visual) -> Option<f32> {
    match &visual.paint {
        Paint::Group(group) => Some(group.opacity),
        _ => None,
    }
}

fn transition<T: Interpolate>(
    now: Duration,
    old: T,
    new: T,
    previous: &Option<Track<T>>,
    timing: Option<Timing>,
) -> Option<Track<T>> {
    // Geometry can change while the renderer is still fading the same target.
    if old == new {
        return previous
            .as_ref()
            .filter(|track| !track.finished(now))
            .cloned();
    }
    let timing = timing?;
    let mut track = previous.clone().unwrap_or_else(|| Track::new(now, old));
    track.retarget_timed(now, new, timing);
    (!track.finished(now)).then_some(track)
}

impl Motion {
    pub fn bytes(&self) -> usize {
        size_of::<Self>()
            + self.offset.as_ref().map_or(0, Track::bytes)
            + self.color.as_ref().map_or(0, Track::bytes)
            + self.opacity.as_ref().map_or(0, Track::bytes)
    }

    pub(super) fn valid(&self, visual: &Visual) -> bool {
        self.offset.as_ref().is_none_or(|track| {
            track.target() == visual.translation && track.values().flatten().all(f32::is_finite)
        }) && self
            .color
            .as_ref()
            .is_none_or(|track| track.target().0 == visual.color)
            && self.opacity.as_ref().is_none_or(|track| {
                Some(track.target()) == opacity(visual)
                    && track.values().all(|value| (0.0..=1.0).contains(&value))
            })
    }

    fn active(&self, now: Duration) -> bool {
        self.offset
            .as_ref()
            .is_some_and(|track| !track.finished(now))
            || self
                .color
                .as_ref()
                .is_some_and(|track| !track.finished(now))
            || self
                .opacity
                .as_ref()
                .is_some_and(|track| !track.finished(now))
    }

    fn sample(&self, frame: &mut Frame, visual: &mut Visual) {
        if let Some(track) = &self.offset {
            visual.translation = frame.play(track);
        }
        if let Some(track) = &self.color {
            visual.color = frame.play(track).0;
        }
        if let (Some(track), Paint::Group(group)) = (&self.opacity, &mut visual.paint) {
            Arc::make_mut(group).opacity = frame.play(track);
        }
    }
}

impl Scene {
    pub fn motions(&self) -> impl Iterator<Item = VisualId> + '_ {
        self.motions.keys().copied()
    }

    pub fn transition(
        &self,
        id: VisualId,
        new: &Visual,
        rule: Animate,
        now: Duration,
    ) -> Option<Motion> {
        let old = self.visual(id)?;
        let empty = Motion::default();
        let previous = self.motions.get(&id).map_or(&empty, Arc::as_ref);
        let motion = Motion {
            offset: transition(
                now,
                old.translation,
                new.translation,
                &previous.offset,
                rule.offset,
            ),
            color: transition(
                now,
                Rgba(old.color),
                Rgba(new.color),
                &previous.color,
                rule.color,
            ),
            opacity: opacity(old)
                .zip(opacity(new))
                .and_then(|(old, new)| transition(now, old, new, &previous.opacity, rule.opacity)),
        };
        motion.active(now).then_some(motion)
    }

    /// The caller retains the model. A sample neither consumes a new epoch nor
    /// advances resource retirement. None means the model is already current.
    pub fn sample(&self, now: Duration) -> Option<(Scene, Duration)> {
        if !self.motions.values().any(|motion| motion.active(now)) {
            return None;
        }
        let mut frame = Frame::new(now, false);
        // Only the model carries the resumable timelines. A sampled scene
        // is independently valid as a frozen snapshot.
        let mut sampled = Scene {
            epoch: self.epoch,
            visuals: self.visuals.clone(),
            fonts: self.fonts.clone(),
            ..Scene::default()
        };
        for (id, motion) in &self.motions {
            motion.sample(&mut frame, sampled.visuals.get_mut(id).unwrap());
        }
        frame.deadline().map(|deadline| (sampled, deadline))
    }

    /// Screen-space rectangular bounds for host presentation feedback.
    pub fn visible_bounds(&self, id: VisualId) -> Option<Rect> {
        let item = self.resolve(id, self.visual(id)?).ok()?;
        item.bounds.intersect(item.clip)
    }

    pub fn damage_since(&self, previous: &Scene) -> Result<Vec<Rect>, Error> {
        let after = self.flatten()?;
        let before = previous.flatten()?;
        let mut damage = Vec::new();
        let fonts_changed = self.fonts != previous.fonts;
        for index in 0..before.len().max(after.len()) {
            let old = before.get(index);
            let new = after.get(index);
            if old != new || fonts_changed {
                for item in [old, new].into_iter().flatten() {
                    if let Some(area) = item.bounds.intersect(item.clip) {
                        damage.push(area);
                    }
                }
            }
        }
        Ok(damage)
    }
}
