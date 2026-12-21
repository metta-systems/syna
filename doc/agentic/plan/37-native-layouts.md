# Native layout follow-up

The [37.3 comparison](37-flutter-catalog.md#373--cross-adapter-checks-and-gap-report)
identified [missing layout behaviors](../../flutter-layouts.md). Responsive, sizing and specialized layouts are implemented.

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

### 37.4 results

[ADR 0083](../adr/0083-responsive-layouts.md) records the accepted crate boundaries
and demonstrations. [Native tests](../../../crates/syna-layout-wrap/tests/responsive.rs)
cover both algorithms at 240 and 300 px, vertical alignment, empty and unbounded
runs, and RTL changes at a fixed width. Direction-only changes now enqueue
the affected branch in the shared layout driver.

[App Center](../../../examples/app-center/src/screens.rs) wraps filter actions
and stacks their group below the field when the row no longer fits. The
[resize test](../../../examples/app-center/src/checks.rs) retains the field.
Fixed-extent slivers still reserve space for extra rows at wide sizes.
Yaru actions use a single-child column to honor their FlexItem dimensions.
See the [37.5 policy review](#overflow-policies) for independent sizing.

Run any Markdown demo, for example `cargo run -p markdown-window-ecs`.
Press F8 and drag the green divider. The pane starts at 80% of the window width.
Press F8 again to restore the standalone reader. [Shared tests](../../../examples/markdown-common/checks/reader.rs)
exercise both breakpoints, editor identity, selection, preedit, Find focus and
accessible bounds. The [Flutter test](../../../examples/markdown-window-flutter/src/reader/split.rs)
also checks the Arabic scroll anchor. At a fixed 1000 px window,
780, 740, 739, 560, 559, 559, 560 and 740 px produced four screen rebuilds
and seven arrangement batches. The repeated width needed neither.

The [shared size binding test](../../../crates/syna-widgets/tests/local_size.rs)
at 600, 600, 590, 559 and 560 px required 1, 0, 0, 1 and 1 follow-up
passes respectively. The initial binding starts in column mode.
The readers control their own pane width. App Center uses LayoutBuilder for
the featured banner to exercise a parent-assigned size. The [adapter tests](../../../crates/syna-flutters/tests/tree.rs)
verify local resizing at a fixed window size, retained keys, no idle rebuilds,
cleanup and deferred allocation for a nested builder. See the [API limits](../../flutter-layouts.md#partial-equivalents).

Both native smoke checks passed. The Markdown smoke check presented after
resize and IME. `just markdown-compare` matched 19 captures and the command
trace against ECS in all five other configurations. The [comparison](../../../examples/markdown-common/comparison.kdl)
captures pixels and accessibility before, during and after F8. A separate
[pointer replay](../../../examples/markdown-common/checks/commands.rs) drags
the divider through both breakpoints and verifies release in every mode.
The split tests exercise reader state and layout programmatically. They do
not measure presentation cadence during native divider dragging.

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

### 37.5 results

[ADR 0084](../adr/0084-sizing-fit-intrinsics.md) records the protocol and crate
boundaries. App Center allocates 84% of the available gallery width up to 648
logical pixels. The same 4:3 tile displays Writer at 1024 × 768 and centers
Impress at 1024 × 720 with space above and below.

The [sizing tests](../../../crates/syna/tests/sizing.rs) change a 640 × 360
subtree from contain to cover and back in a 320 × 240 slot. Contain paints
320 × 180 at y = 30. Cover crops the sides. CPU pixels, hit tests and accessible
bounds agree. Five distinct intrinsic requests through 18 nodes took 90 cache
misses. Repeating them took five root hits and zero additional misses. Changing
font size or locale invalidated the cached path and matched a fresh tree.

The [adapter fixture](../../../crates/syna-flutters/tests/tree.rs) composes all
five layouts and matches ECS slots and accessible bounds at 320 and 460 px
at both 1× and 1.5×. It sets Flutter text to 14 to match the ECS default.
Flutter Text defaults to 16. The native App Center search, retry and back
replay passed. The gallery check runs headlessly.

Run `cargo test --release -p syna --test sizing profile_nested_intrinsics -- --ignored --nocapture`.
Over 512 different widths the nested height query took 10.46 µs p50 and
11.33 µs p95. Immediate repeats took 42 ns p50 and 84 ns p95. These are CPU
measurements on the development Mac, excluding GPU work and presentation.

All six Markdown configurations matched the ECS reference on 19 captures
and the command trace. The following reader CPU baselines come from
`just profile-adapters` after compilation finished. Values are p50 / p95 in
milliseconds. None of these probes measures display cadence.

| Reader | Startup | Resize | Palette |
|---|---|---|---|
| ECS | 1.211 / 1.790 | 0.363 / 0.405 | 0.141 / 0.164 |
| Flutter | 1.225 / 1.876 | 0.380 / 0.444 | 0.142 / 0.162 |
| Syna generated | 1.782 / 2.477 | 0.560 / 0.614 | 0.153 / 0.177 |
| Slint generated | 1.777 / 2.428 | 0.650 / 0.737 | 0.155 / 0.173 |

#### Overflow policies

| Case | Current solution and remaining difference |
|---|---|
| LimitedBox | A toolbar search field with a permanent cap can use `FlexItem.max`. Applying a cap only when the incoming axis is unbounded needs a conditional constraint policy. |
| UnconstrainedBox | A centered, clipped preview can use `FittedBox::new(BoxFit::None)` to measure both axes freely. Releasing just one axis needs a separate policy. |
| OverflowBox | A fractional factor above one enlarges a centered child. Cover crops a scaled image. Arbitrary child bounds and painting outside the parent require explicit overflow support. |
| SizedOverflowBox | A fixed toolbar slot around an unscaled preview works with a fixed placement and BoxFit::None. Passing the original incoming constraints through to a child while reporting an independent size needs a separate algorithm. |

The gallery and toolbar require none of the additional policies. Revisit them
when a port needs the behaviors in the last column.

## 37.6 — Specialized layouts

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

### 37.6 results

[ADR 0085](../adr/0085-specialized-layouts.md) records the decisions.
[Viewport](../../../crates/syna-layout-viewport/src/lib.rs) owns section extents,
visibility, padding, lane geometry and pinned overlap. The original widget
path re-exports the crate. [Flutter](../../../crates/syna-flutters/src/tree/scroll.rs)
maps slots to ECS owners and disposes subscriptions as items leave. A header
shrinks to its minimum and remains pinned. Later sections clip behind it.
Fill uses the larger of its minimum and the space left by preceding sections.

Run `cargo run -p app-center` and open LibreOffice. In a short window, scroll
vertically to collapse the title from 108 to 54 logical pixels. Drag the
gallery horizontally, click a neighboring slice or focus it and use arrows,
Home and End. The current screenshot stays centered on resize. Wheel input
settles after a 100 ms pause. Reduced motion skips interpolation.

[Carousel](../../../crates/syna-layout-viewport/src/carousel.rs) supports
explicit variable widths and symmetric side/center/side weights. The latter
uses constant memory for geometry. [Adapter tests](../../../crates/syna-flutters/tests/tree.rs)
bound a 100,000-item weighted gallery to four slide subscriptions and five
owners including the viewport. Removing it releases the watches. Pinned
and padded placement matches native geometry at 1× and 1.5×. The
[App Center replay](../../../examples/app-center/src/checks.rs) checks clipped
actions, focus, item positions, labels, accessible activation and reduced
motion. Native macOS search, retry and back passed. Screen reader speech
and real trackpad momentum remain manual checks.

[Flow](../../../crates/syna-widgets/src/flow.rs) runs after layout. Its
delegate owns each direct child's paint transform and receives progress,
index, parent size and child slot. Use a wrapper for a separately transformed
child. The action cluster moves without remeasurement. The
[geometry test](../../../crates/syna/tests/sizing.rs) checks hits, accessible
bounds, animation deadlines and cleanup after reparenting.

Run `cargo test --release -p app-center profile_specialized_layouts -- --ignored --nocapture`.
On Apple M3 macOS, working change `mownxkyqozrr`, the release replay samples
160 Flow frames and 240 frames each of header and gallery
scrolling. All Flow frames had zero measurements and arrangements. These
CPU measurements include frame preparation and extraction. They exclude
rendering and presentation, so they cannot establish sustained 120 Hz.

| App Center workload | p50 | p95 |
|---|---:|---:|
| Action Flow | 0.085 ms | 0.094 ms |
| Header collapse and expansion | 0.867 ms | 0.952 ms |
| Weighted gallery | 0.257 ms | 0.269 ms |

All six Markdown configurations matched at 19 captures and the command trace.
The final `just profile-adapters` run without concurrent tests gave these CPU
times in milliseconds (p50 / p95). Allocation and cache miss counters were
unavailable in this replay.

| Reader | Startup | Resize | Palette |
|---|---|---|---|
| ECS | 0.949 / 1.623 | 0.267 / 0.400 | 0.104 / 0.158 |
| Flutter | 0.932 / 1.594 | 0.282 / 0.429 | 0.105 / 0.158 |
| Syna generated | 1.293 / 2.137 | 0.396 / 0.570 | 0.113 / 0.168 |
| Slint generated | 1.034 / 1.316 | 0.376 / 0.461 | 0.089 / 0.110 |

## Shared acceptance checks

Run focused algorithm tests, `just build`, `just clippy`, `just test` and
`just markdown-compare`. Compare identical ECS and adapter fixtures at 1× and 1.5×.
Use `just profile-adapters` for reader CPU baselines and add workload-specific
measurements for each new behavior. Report p50 and p95 separately from GPU and
presentation timing against the 8.33 ms frame budget. Update the inventory with
tested coverage and remaining counterexamples after each milestone.
