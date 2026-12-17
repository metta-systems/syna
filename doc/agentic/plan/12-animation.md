# Phase 12 — Transitions and animation scheduling

[Roadmap](README.md) · [Flexible layout](11-flexible-layout.md) · [Scheduling](../adr/0008-layout-and-scheduling.md)

**Goal** — Give the counter visible interaction feedback and return to idle as soon as motion ends.

## Implementation steps

1. Define transitions for colour, opacity and translation with explicit start time, delay, duration, easing and end value. Use the existing caller-supplied monotonic clock and a deterministic test clock.
2. Sample paint changes without triggering layout. Exercise one layout-affecting transition separately. Keep application state and sampled presentation values distinct.
3. Schedule the next required wakeup through the [scheduler](../../../crates/syna-world/src/schedule.rs). Connect it to host redraw requests. Handle delayed frames, suspension, zero duration and reduced motion.
4. Specify interruption, reversal, cancellation and destruction. Retarget from the current sample. Keep ordered animation commands intact during queue stalls and snapshot recovery.
5. Animate button feedback and a count change. Keep hit regions aligned with the visible controls throughout motion. Evaluate worker-side sampling only after the UI-driven reference is reproducible.

## Acceptance and measurements

- [x] Check start, midpoint, end and interrupted samples against expected values using a fake clock. Test skipped frames, reduced motion and stale timers after deletion.
- [x] Replay input during motion on CPU and GPU. Check activation targets while resizing and after a stalled renderer catches up.
- [x] Measure frame intervals, missed deadlines, layout visits, submissions and idle wakeups. A settled application has no animation deadline or continuous redraw.

## Results

These are the original 60 Hz results. [Phase 14](14-frame-measurements.md) raised the active sampling target to 120 Hz.

Completed 2026-12-17 under [ADR 0018](../adr/0018-animation.md). Run `cargo run -p counter-window`. Use `-- --reduced-motion` to apply final values immediately. This is an application preference. The host does not yet read OS accessibility settings.

[Widget transitions](../../../crates/syna-widgets/src/motion.rs) use cubic ease-out. Hover and release take 120 ms, press takes 80 ms and moves the button down two logical pixels, and enabling or disabling takes 150 ms. Focus changes immediately. Updated count text fades from 25% opacity and moves up five pixels over 180 ms. Presentation offsets add to authored translations. Opacity applies to an entity's own visuals.

[Typed tracks](../../../crates/syna-animation/src/lib.rs) sample absolute monotonic time. The UI requests the earliest of a delay, a transition end and the next 60 Hz sample. The host waits between deadlines, skips hidden frames and catches up on resume. The rate is fixed for this prototype. Application-driven layout transitions can pass their frame to `Ui::update_frame` to share scheduling with widgets.

### Verification

- `cargo run -p counter-window -- --motion` prints the [deterministic trace](12-animation-host.csv). The first release misses the moving button. The second activates once after resize. All 22 timer samples emitted transactions with zero measure or arrange visits. One deliberately late sample missed its deadline by 46.67 ms. Motion ended at 450 ms. An explicit idle probe at 900 ms found no transaction or deadline.
- `--offscreen` runs the same trace through Vello and vello_cpu. It checks button fill and focus pixels and compares retained Metal rendering with full redraws. The [stalled worker test](../../../examples/counter-window/src/widgets/animation.rs) verifies interaction against current UI geometry, ordered commands and snapshot recovery.
- `--smoke` on a 2× macOS host produced [12 timer wakeups](12-live-host.csv) in a debug run. The largest delay beyond the requested wakeup was 8.245 ms. Short intervals occur when different transitions end close together. These timestamps measure UI sampling, not display refresh. No animation deadline remained before resize. `--smoke --reduced-motion` recorded zero animation wakeups.
