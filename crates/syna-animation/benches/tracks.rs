use {
    core::{hint::black_box, time::Duration},
    std::time::Instant,
    syna_animation::{Frame, Timing, Track},
};

fn main() {
    for count in [1_000, 10_000, 100_000] {
        let tracks: Vec<_> = (0..count)
            .map(|index| {
                Track::new(Duration::ZERO, index as f32)
                    .then(0., Timing::millis(1200))
                    .then(1., Timing::millis(180))
            })
            .collect();
        for active in [0, count / 100, count] {
            let mut timings = Vec::new();
            for step in 0..101 {
                let start = Instant::now();
                let mut frame = Frame::new(Duration::from_millis(step * 8), false);
                for track in &tracks[..active] {
                    black_box(frame.play(track));
                }
                assert_eq!(frame.deadline().is_some(), active > 0);
                if step > 0 {
                    timings.push(start.elapsed());
                }
            }
            timings.sort_unstable();
            println!(
                "{count} owners {active} active {} B/track p50 {:?} p95 {:?} p99 {:?}",
                size_of_val(&tracks[0]) + tracks[0].bytes(),
                timings[49],
                timings[94],
                timings[98]
            );
        }
    }
}
