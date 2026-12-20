# ADR 0070 — Resize virtual lists by viewport

Accepted 2026-12-20 for [phase 35.3](../plan/35-resource-optimization.md#353--viewport-resize-investigation). The original width trace missed all 100 deadlines at 1,024 paragraphs.

1. Track independent width and height revisions in `syna-layout` per allocated viewport. A single window flag cannot capture nested slots changing independently. `KeyedList` uses width to validate cached wrapping and height to update coverage. Font and scale changes also invalidate measurements.
2. Keep previous heights as estimates. Resolve visible rows plus overscan before publishing and refine offscreen rows in bounded idle batches. Use indexed prefix sums so correcting an early row costs logarithmic work. Keep eager resize for callers requiring exact totals immediately.
3. Default to the leading key and pixel offset. Chat follows the end only when already there. Markdown keeps a visible caret in view or tracks a display byte through a paragraph reflow. Applications choose the policy, while the list handles alignment and clamping.

The scrollbar extent can change as estimates settle. Idle budgets count rows, so a single expensive row can still exceed the frame budget. Measure CPU work and presented frames separately under [ADR 0068](0068-resource-budgets.md).
