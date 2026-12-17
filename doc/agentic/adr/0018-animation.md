# ADR 0018 — UI-driven transitions

Accepted on 2026-12-17 for [phase 12](../plan/12-animation.md).

Use a portable syna-animation crate for typed interpolation, timing, easing and retargeting. The UI samples transitions against monotonic time. The widget layer owns button feedback and label reveals. Keep application values distinct from presentation. Defer independent worker sampling.

Use cubic ease-out by default. Retarget from the current sample, discard tracks with their entities and finish immediately under reduced motion. Keep focus indication immediate. Schedule only the next required wakeup. Use the latest committed animated geometry for hit testing during worker lag, consistent with [ADR 0014](0014-input-dispatch.md).

The worker receives sampled visuals. A recovery snapshot therefore includes the current presentation. Keep ordered renderer commands separate from coalescible visual changes under [ADR 0010](0010-render-isolation.md).
