# 0084 — Sizing, fitting and intrinsic queries

Accepted on 2026-12-22 for [phase 37.5](../plan/37-native-layouts.md#375--sizing-and-constraints) (1A, 2B, 3B).

## Decision

Keep constraint policies in `syna-layout-sizing`, presentation scaling in
`syna-layout-fit` and intrinsic wrappers in `syna-layout-intrinsic`. Expose the
same algorithms through Syna and the Flutter adapter. App Center chooses its
gallery proportions and supplies the images.

Extend `LayoutAlgorithm` with `arrange_with`. Ordinary layouts keep returning
rectangles through the default implementation. A fitted subtree keeps its
source coordinates. The parent supplies a presentation transform per child
and clips to its allocation. Compose the transform with authored transforms
in shared geometry so painting, inverse pointer mapping and accessible bounds
agree. Changing the fit must republish geometry even if no slot moves.

Expose minimum and maximum intrinsic width at a given height and height at
a given width. Algorithms can specialize intrinsic measurement. The default
propagates cross-axis constraints through the existing arrangement algorithm.
Keep speculative shaping separate from the displayed paragraph.

A bitmap-only fit would leave text and interactive subtrees without equivalent
geometry. Reusing the window size probe would lose the width needed to wrap
text. The [integration tests](../../../crates/syna/tests/sizing.rs) cover both cases.

## Consequences

The extra query path costs work on first use. Tight axes skip it. Cache up to
eight requests per queried entity, evict oldest first and invalidate along the
layout path. This bounds storage while retaining common probes at two sizes.
A sequence of many distinct widths can still miss on every request.
The existing window minimum and preferred size API remains available.
