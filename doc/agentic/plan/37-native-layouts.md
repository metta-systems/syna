# Native layout follow-up

The [37.3 comparison](37-flutter-catalog.md#373--cross-adapter-checks-and-gap-report)
identified [missing layout behaviors](../../flutter-layouts.md). Responsive and sizing
layouts are planned. The order below and the scope of 37.6 are proposed.

Use independent `syna-layout-*` crates by default, typed ECS placement properties and
the existing two-axis constraint protocol under [ADR 0029](../adr/0029-independent-layouts.md)
and [ADR 0079](../adr/0079-layout-constraints.md). Exercise each algorithm through plain
ECS and [Layout<L>](../../../crates/syna-flutters/src/native.rs). Keep Flutter naming
and constructor defaults in the adapter. Review new public APIs and crate boundaries
before implementation.

## 37.4 — Responsive layouts

1. Implement Wrap with both axes, item and run spacing, alignment and RTL. Start
   with App Center filter controls. Add OverflowBar behavior for actions that must
   switch together from a single row to a column.
2. Prototype local constraint observation for LayoutBuilder. The current algorithm
   receives constraints and measures existing children. Selecting a different subtree
   requires reconciliation outside measurement. Compare existing after-layout hooks
   with a constraint notification before extending the scheduler.
3. Put the Markdown reader in a resizable pane. Drive the outline, footer and
   document width from local bounds. Preserve keyed editor and Find instances.

**Check** Three 100 px items with zero gaps occupy two runs at 240 px and one at
300 px. OverflowBar moves all three together. Drag only the divider across 740 and
560 px in both directions. Verify focus, selection, IME, scroll anchor, RTL and
accessible bounds. Count layout passes and rebuilds, including unchanged constraints.

## 37.5 — Sizing and constraints

1. Add AspectRatio and FractionallySizedBox. Define behavior for loose, tight,
   zero and unbounded axes. Use App Center screenshots with different aspect ratios.
2. Add FittedBox using Syna paint transforms and clipping. Compare contain and
   cover for the same child. Keep measured size, paint scale and hit testing distinct.
3. Exercise IntrinsicWidth and IntrinsicHeight with wrapped text. Measure nested
   query costs and cache reuse before extending intrinsic measurement.
4. Evaluate LimitedBox, UnconstrainedBox, OverflowBox and SizedOverflowBox against
   concrete toolbar and preview cases. Record which need new algorithms and which
   can be expressed by existing placement or clipping policies.

**Check** Fit a 16:9 preview inside 320 × 240 and verify the 320 × 180 content
bounds for contain. Check crop, pointer mapping and accessible geometry for cover.
Test conflicting constraints, finite results on unbounded axes and invalidation
after font and locale changes. Compare cached results with a fresh layout.

## 37.6 — Specialized layouts (proposed)

1. Prioritize a pinned or collapsing header and fill-remaining sections in the
   shared virtual viewport. Exercise SliverPersistentHeader, SliverFillRemaining,
   SliverPadding and local sliver constraints. Build an App Center header on top.
2. Try a variable-size screenshot carousel inside vertical Details scrolling.
   Reuse keyed virtualization, gesture routing, focus handling and reduced motion.
3. Evaluate Flow with an animated action cluster. Check whether existing paint
   transforms already provide the behavior before introducing a layout algorithm.

**Check** Verify scroll continuity, bounded mounted owners and watches, keyboard
navigation, hit targets and accessibility during collapse and resize. Measure whether
paint-only movement avoids remeasurement. Keep platform-specific bar styling and
pull-to-refresh gestures separate from geometry.

## Shared acceptance checks

Run focused algorithm tests, `just build`, `just clippy`, `just test` and
`just markdown-compare`. Compare identical ECS and adapter fixtures at 1× and 1.5×.
Use `just profile-adapters` for reader CPU baselines and add workload-specific
measurements for each new behavior. Report p50 and p95 separately from GPU and
presentation timing against the 8.33 ms frame budget. Update the inventory with
tested coverage and remaining counterexamples after each milestone.
