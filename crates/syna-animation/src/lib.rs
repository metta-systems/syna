//! Deterministic transitions. The caller supplies one monotonic time per frame.
#![no_std]
extern crate alloc;

use core_maths::CoreFloat;

mod track;

use core::time::Duration;
pub use track::Track;

// CSS ease-out and ease-in-out share the y controls (0, 1).
// Invert monotone x with a bounded search, including flat endpoints.
fn css_ease(progress: f32, first: f32, second: f32) -> f32 {
    if progress <= 0. || progress >= 1. {
        return progress;
    }
    let (mut low, mut high) = (0., 1.);
    for _ in 0..18 {
        let t = (low + high) * 0.5;
        let x = 3. * (1. - t) * t * ((1. - t) * first + t * second) + t * t * t;
        if x < progress { low = t } else { high = t }
    }
    let t = (low + high) * 0.5;
    t * t * (3. - 2. * t)
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Easing {
    Linear,
    EaseOut,
    EaseInOut,
    #[default]
    CubicOut,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Timing {
    pub delay: Duration,
    pub duration: Duration,
    pub easing: Easing,
}

impl Timing {
    pub fn millis(duration: u64) -> Self {
        Self {
            duration: Duration::from_millis(duration),
            ..Default::default()
        }
    }
}

pub trait Interpolate: Copy + PartialEq {
    fn interpolate(self, end: Self, progress: f32) -> Self;
}

impl Interpolate for f32 {
    fn interpolate(self, end: Self, progress: f32) -> Self {
        self + (end - self) * progress
    }
}

impl Interpolate for [f32; 2] {
    fn interpolate(self, end: Self, progress: f32) -> Self {
        core::array::from_fn(|index| self[index].interpolate(end[index], progress))
    }
}

/// Packed, straight RGBA with alpha in the low byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgba(pub u32);

impl Interpolate for Rgba {
    fn interpolate(self, end: Self, progress: f32) -> Self {
        let start = self.0.to_be_bytes();
        let finish = end.0.to_be_bytes();
        Self(u32::from_be_bytes(core::array::from_fn(|index| {
            let channel = f32::from(start[index]).interpolate(f32::from(finish[index]), progress);
            CoreFloat::round(channel) as u8
        })))
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Transition<T> {
    from: T,
    target: T,
    start: Duration,
    timing: Timing,
}

impl<T: Interpolate> Transition<T> {
    pub fn settled(value: T) -> Self {
        Self {
            from: value,
            target: value,
            start: Duration::ZERO,
            timing: Timing::default(),
        }
    }

    /// After sampling, a live transition needs another frame even if the
    /// interpolated value has already rounded to its target.
    pub fn is_active(&self) -> bool {
        self.from != self.target
    }

    pub fn target(&self) -> T {
        self.target
    }

    pub fn retarget(&mut self, now: Duration, target: T, timing: Timing) {
        if target == self.target {
            return;
        }
        *self = Self {
            from: self.value(now),
            target,
            start: now.saturating_add(timing.delay),
            timing,
        };
    }

    pub fn cancel(&mut self, now: Duration) {
        *self = Self::settled(self.value(now));
    }

    pub fn value(&self, now: Duration) -> T {
        if now < self.start {
            return self.from;
        }
        let elapsed = now - self.start;
        if elapsed >= self.timing.duration {
            return self.target;
        }
        let progress = elapsed.as_secs_f32() / self.timing.duration.as_secs_f32();
        let eased = match self.timing.easing {
            Easing::Linear => progress,
            Easing::EaseOut => css_ease(progress, 0., 0.58),
            Easing::EaseInOut => css_ease(progress, 0.42, 0.58),
            Easing::CubicOut => 1. - (1. - progress).powi(3),
        };
        self.from.interpolate(self.target, eased)
    }
}

/// Accumulate the earliest wakeup across all live transitions.
pub struct Frame {
    pub now: Duration,
    reduced: bool,
    next: Option<Duration>,
    tick: Duration,
}

impl Frame {
    pub fn new(now: Duration, reduced: bool) -> Self {
        // Align to the shared clock so late timer wakes do not accumulate drift.
        let nanos = u64::from(now.subsec_nanos());
        let next = (nanos * 120 / 1_000_000_000 + 1) * 1_000_000_000;
        let tick = Duration::from_nanos(next.div_ceil(120) - nanos);
        Self {
            tick,
            now,
            reduced,
            next: None,
        }
    }

    pub fn deadline(&self) -> Option<Duration> {
        self.next
    }

    pub fn sample<T: Interpolate>(&mut self, track: &mut Transition<T>) -> T {
        let end = track.start.saturating_add(track.timing.duration);
        if self.reduced || self.now >= end || track.from == track.target {
            *track = Transition::settled(track.target);
            return track.target;
        }
        let deadline = if self.now < track.start {
            track.start
        } else {
            end.min(
                self.now
                    .saturating_add(Duration::from_nanos(1_000_000_000u64.div_ceil(120))),
            )
        };
        self.next = Some(
            self.next
                .map_or(deadline, |previous| previous.min(deadline)),
        );
        track.value(self.now)
    }
}

#[cfg(test)]
mod tests {
    use {super::*, Duration as Time};

    fn ms(value: u64) -> Time {
        Time::from_millis(value)
    }

    #[test]
    fn live_motion_requests_120_hz_and_stops_at_the_end() {
        let mut track = Transition::settled(0f32);
        track.retarget(ms(0), 1., Timing::millis(100));
        let mut now = ms(0);
        for _ in 0..12 {
            let mut frame = Frame::new(now, false);
            frame.sample(&mut track);
            let next = frame.deadline().unwrap();
            assert!(next > now && next - now <= Time::from_nanos(8_333_334));
            now = next;
        }
        assert_eq!(now, ms(100));
        let mut frame = Frame::new(now, false);
        assert_eq!(frame.sample(&mut track), 1.);
        assert_eq!(frame.deadline(), None);
    }

    #[test]
    fn delayed_start_interruption_reversal_and_skipped_frames() {
        let mut track = Transition::settled(0f32);
        track.retarget(
            ms(5),
            8.,
            Timing {
                delay: ms(10),
                ..Timing::millis(100)
            },
        );
        let mut early = Frame::new(ms(10), false);
        assert_eq!(early.sample(&mut track), 0.);
        assert_eq!(early.deadline(), Some(ms(15)));
        assert_eq!(track.value(ms(15)), 0.);
        assert_eq!(track.value(ms(65)), 7.);
        track.retarget(
            ms(65),
            0.,
            Timing {
                easing: Easing::Linear,
                ..Timing::millis(60)
            },
        );
        assert_eq!(track.value(ms(65)), 7.);
        assert_eq!(track.value(ms(95)), 3.5);
        assert_eq!(track.value(ms(125)), 0.);
        let mut late = Frame::new(ms(500), false);
        assert_eq!(late.sample(&mut track), 0.);
        assert_eq!(late.deadline(), None);
    }

    #[test]
    fn cancellation_and_reduced_motion_leave_no_deadline() {
        let mut offset = Transition::settled([0., 0.]);
        offset.retarget(ms(0), [8., 16.], Timing::millis(100));
        offset.cancel(ms(50));
        let mut frame = Frame::new(ms(60), false);
        assert_eq!(frame.sample(&mut offset), [7., 14.]);
        let mut color = Transition::settled(Rgba(0));
        color.retarget(ms(0), Rgba(0xffffffff), Timing::millis(100));
        assert_eq!(color.value(ms(50)), Rgba(0xdfdfdfdf));
        let mut reduced = Frame::new(ms(5), true);
        assert_eq!(reduced.sample(&mut color), Rgba(0xffffffff));
        assert_eq!(reduced.deadline(), None);
        offset.retarget(ms(60), [0., 0.], Timing::millis(0));
        assert_eq!(frame.sample(&mut offset), [0., 0.]);
        assert_eq!(frame.deadline(), None);
    }
}

#[test]
fn css_curves_invert_the_time_axis() {
    assert!((css_ease(0.5, 0., 0.58) - 0.68464).abs() < 0.00001);
    assert!((css_ease(0.5, 0.42, 0.58) - 0.5).abs() < 0.00001);
}
