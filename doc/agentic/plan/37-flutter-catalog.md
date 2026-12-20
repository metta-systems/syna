# Phase 37 — Flutter authoring and App Center

Planned under [ADR 0039](../adr/0039-flutter-adapter.md), [independent layout](../adr/0029-independent-layouts.md) and [phase order](../adr/0075-follow-up-order.md). [ADR 0078](../adr/0078-flutter-crates.md) assigns widget behavior to `syna-flutters`, Ubuntu controls to `syna-yaru` and portable providers to `syna-riverpod`.

## Compatibility target

[ADR 0077](../adr/0077-flutter-target.md) sets Flutter as the target. Design an idiomatic Rust API that lets Flutter developers recognize widget composition, build context, state ownership, keys, layout and provider watches. Draw on `~/Projects/butterfly` for concise Rust expressions such as `row!`, `column!` and chained modifiers. Builds and tests must work without that checkout.

Port [Ubuntu App Center](https://github.com/ubuntu/app-center/tree/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib) into one `examples/app-center` package. Compare the Rust implementation with upstream Dart for structure and interaction, and with the [Store captures](https://snapcraft.io/snap-store) for appearance. Preserve upstream widget boundaries, navigation and provider responsibilities where practical. Record every workaround that forces a Flutter developer to restructure a screen or reach into the ECS.

## 37.0 — Replace the constraint API

[ADR 0079](../adr/0079-layout-constraints.md) replaces the width callback with [Constraints](../../../crates/syna-layout/src/lib.rs) before widget work. The Flutter adapter can alias this type later.

### Migrating a layout

- Accept `constraints: Constraints` and `measure: &mut dyn FnMut(usize, Constraints) -> Measurement`. Pass `Constraints::tight(slot.size)` for an allocation, `Constraints::loose(maximum)` for a size cap and `Constraints::default()` for an unbounded query.
- Deflate padding before measuring. Use `bounds.loosen().tighten(Some(width), None)` for a known width with a loose height. Test `has_bounded_width()` and `has_bounded_height()` before fixing an axis to its maximum. Constrain the reported size.
- Flex probes the natural main extent and applies allocated lengths. Loose bounds let controls shrink-wrap. Stack handles stretch independently per axis. Absolute uses explicit dimensions or opposing edges. Grid supplies known row heights during column measurement and resolves wrapped rows at their column width.
- The [driver](../../../crates/syna-core/src/layout.rs) caches preferred measurements by both minima and maxima. A height-only change can reuse a paragraph at the same wrapping width. The inspector records both ranges.

### Regression checks

The [thumbnail test](../../../crates/syna-layout-flex/tests/constraints.rs) exercises the production driver. In a 300-wide row with a 120 × 60 proportional thumbnail, heights 60 → 30 → 60 now place the sibling at 120 → 60 → 120. The old positions were 120 → 120 → 120. Additional checks cover unbounded nested flex, cache reuse, padding, loose controls, grid spans, absolute edges, stack alignment and paragraph reuse.

### Measurements

On the Apple silicon macOS host, run `just profile-resize` in release mode. One baseline run preceded the API change. Two repeat runs followed it. Each trace uses 100 measured samples after warmup. These CPU timings exclude GPU completion and display cadence.

| Trace | Before | After, two runs |
|---|---:|---:|
| 128 paragraphs, isolated height layout p50 | 8.67 µs | 9.42 / 10.54 µs |
| 128 paragraphs, isolated width layout p50 | 18.83 µs | 19.04 / 18.79 µs |
| ECS reader, 100k drag p99 | 0.236 ms | 0.255 / 0.221 ms |
| Syna reader, 100k drag p99 | 0.335 ms | 0.338 / 0.329 ms |
| ECS reader, 65,540-byte block p99 | 2.53 ms | 2.78 / 2.59 ms |
| Syna reader, 65,540-byte block p99 | 3.83 ms | 4.17 / 3.98 ms |

The height-only layout median increased by 0.75–1.87 µs. Both repeat runs kept the same maximum text layout counts and zero anchor drift in the 100k drag. Neither repeat exceeded 8.33 ms. A separate run during a concurrent workspace build missed the budget 16 times on the Syna long block. Keep build contention separate from the isolated measurements.

The preferred-cache probe saw one hit for three requests with identical maxima and alternating height minima. The [text test](../../../examples/declarative/src/tests/responsive.rs) observed no extra shaping or line layouts across four height changes. `just markdown-compare` matched all 15 captures and the command trace for generated and runtime Syna and Slint against ECS.

## 37.1 — Widget proof and first App Center flow

1. Implement a small search row and a wrapping app card as Flutter-style Rust widgets. Embed an ordinary Syna text field. Retain ECS owners and use existing input, painting, semantics and inspection. Count descriptions, live entities and subscriptions through rebuilds.
2. Test [BoxConstraints](https://api.flutter.dev/flutter/rendering/BoxConstraints-class.html) with bounded and unbounded axes, tight and loose flex children, nested columns, padding, alignment, overflow and text scale.
3. Reorder keyed siblings, change a widget type under the same key and unmount a watched subtree. Check focus, selection, state retention, disposal and stale callbacks. Keep reusable behavior outside the example.

### First end-to-end App Center flow

Port the Explore shell, search and one card opening Details. Compare the Dart and Rust build methods side by side. Keep the widget hierarchy, event handlers and provider reads recognizable. Use Syna’s Fluent support for localized messages. Verify loading, data, error, retry, keyboard activation and return focus with mock providers. Identify reusable Yaru components as the screens require them.

## 37.2 — Ubuntu screen fidelity

| Reference | Exercise |
|---|---|
| [Explore](https://dashboard.snapcraft.io/site_media/appmedia/2026/04/Screenshot_From_2026-04-14_10-38-37-1776162908.png) | Rail, search, featured banner, icons, ratings, responsive cards, mixed scrolling sections and lazy grids |
| [Details](https://dashboard.snapcraft.io/site_media/appmedia/2026/04/Screenshot_From_2026-04-14_10-39-45-1776162908.png) | Back navigation, publisher, install state, channel selection, metadata, screenshot gallery |
| [Manage](https://dashboard.snapcraft.io/site_media/appmedia/2026/04/Screenshot_From_2026-04-14_10-42-56-1776162908.png) | Updates, installed search, format filters, sort, system toggle and row actions |

Follow the [search implementation](https://github.com/ubuntu/app-center/blob/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib/search/search_page.dart) for query results. Inventory remaining upstream routes and mark unported screens explicitly. Compare content bounds at reference sizes, typography, spacing, colors, focus, accessible names and navigation. Record asset and window-decoration differences. Use deterministic replay for regressions.

## Provider integration with phase 38

Keep providers usable outside Flutter. Offer a default integration through the adapter. Start with the smallest real scoped read, watch, derived value and override path needed by App Center. Expand lifecycle, invalidation and isolation tests in phase 38. Avoid a temporary second reactive graph.

Use in-memory package providers exclusively on macOS. Cover loading, empty, partial source failure, late search responses, retry, same-name Snap and Deb entries, changed plans, cancellation, progress, failure and success. Confirm that mock changes propagate across pages. Defer snapd, PackageKit, AppStream and authorization to Linux integration.

## 37.3 — Cross-adapter checks and gap report

Add the independent Flutter-style Markdown reader required by [ADR 0047](../adr/0047-declarative-composition.md). Run the same replay as ECS. For both apps classify each capability as already supported, adapter work, shared Syna change or unresolved. Keep reproducible counterexamples. Passing a finite screen suite cannot establish a strict superset of Flutter.

## Widget construction

Compare the category tile in [ExplorePage](https://github.com/ubuntu/app-center/blob/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib/explore/explore_page.dart) with the Rust call site below. The Dart row wraps an icon, a fixed gap and an expanded one-line localized label. The enclosing tap target and semantics remain separate widgets.

```rust
row![
    Icon::new(category.icon(true)),
    SizedBox::width(8.0),
    Expanded::new(
        Text::new(category.localize(context))
            .max_lines(1)
            .overflow(TextOverflow::Ellipsis),
    ),
]
.main_axis_size(MainAxisSize::Min)
```

Use `row!` and `column!` as shorthand for typed builders under [ADR 0078](../adr/0078-flutter-crates.md). Verify ordinary application widgets can participate without editing a central widget enum. Check the [search sort menu](https://github.com/ubuntu/app-center/blob/2b5dab45a6d322bf843f4df64c74c0c7abab7c56/packages/app_center/lib/search/search_page.dart) for a watched selection and a deferred change callback that does not retain a borrowed build context.
