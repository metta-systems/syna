# ADR 0032 — Declarative tracks and independent visual sampling

Accepted 2026-12-18 for [phase 25](../plan/25-declarative-animations.md). Updates [ADR 0018](0018-animation.md) and [input dispatch](0014-input-dispatch.md) for renderer-owned motion.

1. Compose typed value tracks in `syna-animation`. Offer Slint-style declarations on components for property changes. A declaration observes a target and leaves literals and bindings intact.
2. Reverse by running the same playhead backwards, preserving the original easing and elapsed distance. For a different destination, begin at the current sample. Cancellation holds the sampled value. Reduced motion settles at the requested destination.
3. Keep layout and component logic on the UI thread. Send visual tracks with scene transactions for independent render-worker sampling. Preserve target values and timeline origins in snapshots. Remove tracks with generational owners. Use the latest successfully presented geometry for moving controls. A host present request is the available approximation until the platform supplies actual display timestamps.

The compositor owns window and workspace animation during future Vesper integration. Cached scrolling requires a retained scroll cache. Both remain outside the host reader demonstration. Existing UI-driven transitions retain their current scheduling and hit policy.
