# Phase 11 — Flexible container layout

[Roadmap](README.md) · [Widgets](10-widgets.md) · [Layout constraints](../adr/0008-layout-and-scheduling.md)

**Goal** — Resize the counter naturally using rows, columns, padding, gaps, alignment and flexible child sizing.

## Implementation steps

1. Extend [syna-layout](../../../crates/syna-layout/src/lib.rs) with a reference row and column algorithm. Define main and cross axes, min/max constraints, fixed and flexible children, padding and inter-child gaps.
2. Subtract padding and gaps, measure intrinsic sizes, then distribute surplus or deficit by weight. Clamp to limits and redistribute remaining space. Define overflow, unbounded axes and rounding.
3. Remeasure wrapped text at its allocated width. Place children using start, centre, end, stretch and text baseline alignment where applicable. Propagate final clips to extraction and hit testing.
4. Connect container properties to measure and arrange invalidation. Retain fixed viewport isolation when externally reported metrics are stable.
5. Replace hand-positioned counter controls with a padded column and a button row. Exercise narrow, wide and fractional-scale windows.

## Acceptance and measurements

- [ ] Check empty and nested containers, zero space, oversized content, unequal weights, min/max limits, baseline alignment and wrapping.
- [ ] Compare incremental geometry, hit regions and clips to a fresh layout over a seeded resize and edit trace. Check rounding at shared edges.
- [ ] Measure layout visits, text remeasurement, cache hits and convergence. An isolated change leaves an unrelated fixed viewport untouched.

**Decisions before implementation** — Choose sizing units, grow and shrink rules, overflow policy, rounding and the supported subset of flex behaviour.
