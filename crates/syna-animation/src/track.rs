use {
    super::{Duration, Frame, Interpolate, Timing, Transition},
    alloc::vec::Vec,
};

/// A sequence on an absolute monotonic clock. Reversing keeps the original
/// segment boundaries and easing curves, including holds between segments.
#[derive(Clone, Debug, PartialEq)]
pub struct Track<T> {
    initial: T,
    segments: Vec<(Timing, T)>,
    length: Duration,
    origin: Duration,
    position: Duration,
    backwards: bool,
}

impl<T: Interpolate> Track<T> {
    pub fn new(now: Duration, initial: T) -> Self {
        Self {
            initial,
            segments: Vec::new(),
            length: Duration::ZERO,
            origin: now,
            position: Duration::ZERO,
            backwards: false,
        }
    }

    pub fn then(mut self, target: T, timing: Timing) -> Self {
        self.length = self
            .length
            .saturating_add(timing.delay)
            .saturating_add(timing.duration);
        // Most property declarations contain a single segment.
        if self.segments.len() < 2 {
            self.segments.reserve_exact(1);
        }
        self.segments.push((timing, target));
        self
    }

    pub fn bytes(&self) -> usize {
        self.segments.capacity() * size_of::<(Timing, T)>()
    }

    pub fn values(&self) -> impl Iterator<Item = T> + '_ {
        core::iter::once(self.initial).chain(self.segments.iter().map(|&(_, value)| value))
    }

    fn end(&self) -> T {
        self.segments
            .last()
            .map_or(self.initial, |&(_, value)| value)
    }

    pub fn target(&self) -> T {
        if self.backwards {
            self.initial
        } else {
            self.end()
        }
    }

    fn cursor(&self, now: Duration) -> Duration {
        let elapsed = now.saturating_sub(self.origin);
        if self.backwards {
            self.position.saturating_sub(elapsed)
        } else {
            self.position.saturating_add(elapsed).min(self.length)
        }
    }

    pub fn finished(&self, now: Duration) -> bool {
        let remaining = if self.backwards {
            self.position
        } else {
            self.length - self.position
        };
        now >= self.origin.saturating_add(remaining)
    }

    pub fn reverse(&mut self, now: Duration) {
        self.position = self.cursor(now);
        self.origin = now;
        self.backwards = !self.backwards;
    }

    /// A directional rule with a different timing starts at the current sample.
    /// Matching timings retain the ordinary playhead reversal behavior.
    pub fn retarget_timed(&mut self, now: Duration, target: T, timing: Timing) {
        if self.target() != target && self.segments.len() == 1 && self.segments[0].0 != timing {
            *self = Self::new(now, self.value(now)).then(target, timing);
        } else {
            self.retarget(now, target, timing);
        }
    }

    pub fn retarget(&mut self, now: Duration, target: T, timing: Timing) {
        if self.target() == target {
            return;
        }
        let opposite = if self.backwards {
            self.end()
        } else {
            self.initial
        };
        if target == opposite && !self.finished(now) {
            self.reverse(now);
        } else {
            *self = Self::new(now, self.value(now)).then(target, timing);
        }
    }

    pub fn cancel(&mut self, now: Duration) -> T {
        let value = self.value(now);
        *self = Self::new(now, value);
        value
    }

    pub fn value(&self, now: Duration) -> T {
        self.sample(now, Duration::ZERO).0
    }

    fn sample(&self, now: Duration, tick: Duration) -> (T, Option<Duration>) {
        if self.finished(now) {
            return (self.target(), None);
        }
        if now < self.origin && self.position == Duration::ZERO && !self.backwards {
            return (self.initial, Some(self.origin));
        }
        let position = self.cursor(now);
        let mut start = Duration::ZERO;
        let mut from = self.initial;
        let wake = |distance: Duration| Some(now.max(self.origin).saturating_add(distance));
        for &(timing, target) in &self.segments {
            let begin = start.saturating_add(timing.delay);
            let end = begin.saturating_add(timing.duration);
            if position < begin || (self.backwards && position == begin && begin > start) {
                return (
                    from,
                    wake(if self.backwards {
                        position - start
                    } else {
                        begin - position
                    }),
                );
            }
            if position < end || (self.backwards && position == end && end > begin) {
                let transition = Transition {
                    from,
                    target,
                    start: begin,
                    timing,
                };
                let distance = if self.backwards {
                    position - begin
                } else {
                    end - position
                };
                return (transition.value(position), wake(distance.min(tick)));
            }
            start = end;
            from = target;
        }
        (from, None)
    }
}

impl Frame {
    /// Play any number of independent sequences in parallel on one clock.
    /// The shortest track holds its endpoint while longer tracks continue.
    pub fn play<T: Interpolate>(&mut self, track: &Track<T>) -> T {
        if self.reduced {
            return track.target();
        }
        let (value, next) = track.sample(self.now, self.tick);
        if let Some(deadline) = next {
            self.next = Some(self.next.map_or(deadline, |old| old.min(deadline)));
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use {super::*, crate::Easing};

    fn ms(time: u64) -> Duration {
        Duration::from_millis(time)
    }

    #[test]
    fn late_wake_uses_the_next_clock_boundary_and_future_cut_waits() {
        let track = Track::new(ms(0), 0.).then(1., Timing::millis(100));
        let mut frame = Frame::new(ms(10), false);
        frame.play(&track);
        assert_eq!(frame.deadline(), Some(Duration::from_nanos(16_666_667)));
        let cut = Track::new(ms(50), 1.).then(0., Timing::default());
        let mut early = Frame::new(ms(20), false);
        assert_eq!(early.play(&cut), 1.);
        assert_eq!(early.deadline(), Some(ms(50)));
        assert_eq!(cut.value(ms(50)), 0.);
    }

    #[test]
    fn reversal_retraces_original_easing_across_segments_and_delay() {
        let mut track = Track::new(ms(10), 0.).then(1., Timing::millis(100)).then(
            3.,
            Timing {
                delay: ms(20),
                ..Timing::millis(100)
            },
        );
        let original = track.clone();
        assert_eq!(track.value(ms(60)), 0.875);
        track.reverse(ms(160));
        for elapsed in 0..=150 {
            assert_eq!(
                track.value(ms(160 + elapsed)),
                original.value(ms(160 - elapsed))
            );
        }
        let mut frame = Frame::new(ms(200), false);
        assert_eq!(frame.play(&track), 1.);
        assert_eq!(frame.deadline(), Some(ms(210)));
        track.reverse(ms(220));
        assert_eq!(track.value(ms(230)), original.value(ms(110)));
        assert_eq!(track.value(ms(500)), 3.);
    }

    #[test]
    fn retarget_cancel_and_parallel_deadlines() {
        let mut offset = Track::new(ms(0), [0., 0.]).then(
            [10., 20.],
            Timing {
                duration: ms(100),
                easing: Easing::Linear,
                ..Timing::default()
            },
        );
        let fade = Track::new(ms(0), 0.).then(
            1.,
            Timing {
                delay: ms(55),
                ..Timing::default()
            },
        );
        let mut frame = Frame::new(ms(50), false);
        assert_eq!(frame.play(&offset), [5., 10.]);
        assert_eq!(frame.play(&fade), 0.);
        assert_eq!(frame.deadline(), Some(ms(55)));
        assert_eq!(fade.value(ms(55)), 1.);
        offset.retarget(ms(50), [0., 0.], Timing::millis(100));
        assert_eq!(offset.value(ms(75)), [2.5, 5.]);
        offset.retarget(ms(75), [100., 100.], Timing::millis(100));
        assert_eq!(offset.value(ms(75)), [2.5, 5.]);
        let mut reduced = Frame::new(ms(80), true);
        assert_eq!(reduced.play(&offset), [100., 100.]);
        assert_eq!(reduced.deadline(), None);
        let held = offset.cancel(ms(90));
        assert_eq!(offset.value(ms(999)), held);
        assert!(offset.finished(ms(90)));
    }
}
