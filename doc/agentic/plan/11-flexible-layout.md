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

- [x] Check empty and nested containers, zero space, oversized content, unequal weights, min/max limits, baseline alignment and wrapping.
- [x] Compare incremental geometry, hit regions and clips to a fresh layout over a seeded resize and edit trace. Check rounding at shared edges.
- [x] Measure layout visits, text remeasurement, cache hits and convergence. An isolated change leaves an unrelated fixed viewport untouched.

## Results

Completed 2026-12-17 under [ADR 0016](../adr/0016-flex-layout.md). [Flex::solve](../../../crates/syna-layout-flex/src/lib.rs) takes child measurement callbacks. The [layout driver](../../../crates/syna-core/src/layout.rs) caches two preferred widths per node and invalidates them along the logical path. Changing a fixed viewport's item limits reaches its parent. A text edit inside that viewport only visited the viewport and label in the isolation test.

The [counter](../../../examples/counter-window/src/widgets.rs) centres a column inside 16 logical pixels of padding. Its button row has a 12-pixel gap, two 180-pixel bases and equal shrink weights. Try `cargo run -p counter-window` and resize the window. Very narrow windows clip content once constraints prevent further shrinkage. Buttons remain on one line of controls.

Run `cargo run -p counter-window -- --layout` to reproduce the [64-step trace](11-layout-host.csv) with seed `0x5a17`. It alternates resizes, signal changes, gap edits and idle steps. Each step compares retained geometry, clipped visuals and sampled pointer targets against a fresh tree. Both trees use the same solver. Separate [numeric tests](../../../crates/syna-layout/tests/flex.rs) check allocation and alignment.

| Metric | Total |
| --- | ---: |
| Arrangement visits | 544 |
| Measurements | 642 |
| Measurement cache hits | 738 |
| Text layouts | 184 |
| Arrangement batches | 48 |

All 16 idle steps skipped arrangement and text layout. Each edit or resize converged in one arrangement batch. Skipping intrinsic row measurements for explicit bases reduced text layouts from 240 to 184.

Run `--offscreen` for CPU and Metal checks at 1×, 1.25×, 1.5× and 2×. Both renderers round absolute rectangle and clip edges in physical pixels. Glyph positions stay fractional. The `--smoke` replay checks startup, input, resize and restore on the host display.
