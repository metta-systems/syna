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

- [ ] Check start, midpoint, end and interrupted samples against expected values using a fake clock. Test skipped frames, reduced motion and stale timers after deletion.
- [ ] Replay input during motion on CPU and GPU. Check activation targets while resizing and after a stalled renderer catches up.
- [ ] Measure frame intervals, missed deadlines, layout visits, submissions and idle wakeups. A settled application has no animation deadline or continuous redraw.

**Decisions before implementation** — Choose the animation API, easing defaults, ownership of presentation state, hit testing during worker lag and reduced-motion behaviour.
