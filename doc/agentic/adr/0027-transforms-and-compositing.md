# ADR 0027 — Affine placement and isolated opacity

Accepted on 2026-12-17 for [phase 21](../plan/21-transforms-and-compositing.md).

## Decisions

1. Expose Kurbo’s `Affine` through `syna::paint`. Set `PaintStyle::TRANSFORM` on any entity. One matrix supports rotation, nonuniform scaling, reflection, shear and explicit pivots without separate properties for each operation. Apply it relative to the arranged top-left, then add translation and animated offset in parent space. Ancestors compose outside that placement. Layout measurements stay unchanged.
2. Keep `OPACITY` per visual for existing animations. Set `GROUP_OPACITY` to composite the subtree once. Multiplying each child's alpha would make two overlapping opaque children at half opacity produce 75% coverage in the overlap. An isolated group produces 50% throughout.
3. Accept finite singular matrices so animations can pass through zero scale. Skip painting and targeting while collapsed. Drop pointer capture and clear ineligible focus following [input policy](0014-input-dispatch.md). Retain entities, drafts and selections. Restore eligibility when the mapping becomes invertible. Reject nonfinite coefficients.

## Consequences

The [scene](../../../crates/syna-scene/src/lib.rs) retains a group anchor even on a container without a background. Clips stay in their owner's coordinates. Compare resolved old and new ink to compute damage. Both backends open and close groups in painter order. Full opacity requires no isolated layer.

Use the [dispatcher](../../../crates/syna-input/src/lib.rs) for committed placement. Map pointer coordinates through the inverse and project local caret and accessibility rectangles into window-aligned bounds. Window overlays retain their logical owner and start a fresh visual chain. [UI sampling](0018-animation.md) remains authoritative during worker lag.
