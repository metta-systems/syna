# Phase 22 — Layout containers and Markdown reading

[Roadmap](../implementation-plan.md#22-layout-containers) · [Flex](../adr/0016-flex-layout.md) · [Keyed rows](../adr/0022-accessible-list.md) · [Markdown modes](../adr/0025-markdown-demo.md) · [Transforms](../adr/0027-transforms-and-compositing.md)

## Accepted Markdown decisions

[ADR 0028](../adr/0028-markdown-model.md) separates `syna-markdown` from `examples/markdown-window`. Use CommonMark with tables, task lists, strikethrough and footnotes.

## Accepted layout API

[Attached properties](../../research/02-framework-deep-dive.md#attached-properties) and the [GridPlacement example](../../research/03-ecs-and-render-isolation.md#4-ecs-as-an-extensible-property-system) separate a widget’s behavior from its placement by its parent. [Incremental layout](../../research/04-hierarchical-reactive-ecs.md#12-incremental-layout) keeps traversal, repeated measurement and caching coordinated.

[ADR 0029](../adr/0029-independent-layouts.md) adopts the open protocol. Give each layout its own crate by default. Expose typed ECS properties directly and allow toolkit adapters to provide helper traits and functions.

- Each container selects one active algorithm. Its configuration describes how it arranges its children. The parent’s algorithm reads its own optional placement components from direct children. A grid cell can itself host a flex column.
- Keep placement values typed, non-inherited, validated and bindable. Reparenting preserves unrelated metadata. Invalidate the affected old and new layout paths. Test that changing dormant grid placement under a flex parent leaves geometry unchanged.
- Prove extensibility with a layout defined outside core using its own placement component. Keep child measurement, cache validity, layout boundaries and publication under the shared driver.
- Exercise intrinsic sizing, constrained measurement and arrangement through the same algorithm selection. Keep the existing row and column builders.

## Implementation steps

1. Record a release baseline for layout, scrolling and host startup. Keep the existing counter and chat traces as regressions.
2. Extract flex into `syna-layout-flex`. Implement grid and stack in `syna-layout-grid` and `syna-layout-stack`. Keep the protocol in `syna-layout`. Support fixed, intrinsic and fractional tracks, explicit cells, spans, gaps and padding. Resolve widths before measuring wrapped heights. Test bounded and unbounded axes, spanning items and overflow.
3. Use `syna-layout-absolute` to position children against the parent content box. Exclude them from flow and intrinsic size. Retain ancestor transforms, clipping and painter order. Reserve window overlays for escaping those boundaries.
4. Wire measurement, arrangement, invalidation and window sizing through `syna-core`. Expose builders through `syna-widgets` and the facade. Preserve row and column helpers. Compare incremental and fresh geometry, clips, hit targets and semantics after resize, content changes and reparenting.
5. Keep original UTF-8 bytes and derive headings, paragraphs, nested lists, links, fenced code and all four extensions with source ranges. Track inline source boundaries where displayed text differs from source. Test escapes, entities, repeated headings, emoji, CRLF and incomplete fences. Never execute embedded HTML or fetch resources during parsing.
6. Build a read-only host with a bundled document and optional local file. Use a grid for the outline and reading column, a stack for floating controls and local absolute positioning for their anchors. Collapse the outline on narrow windows. Support keyboard scrolling, outline navigation and accessible document structure.
7. Reuse variable-height virtualization. Preserve the first visible block and its local offset during reflow. Exercise long unbroken lines, nested lists, wide code blocks and content inserted above the viewport. Compare a fresh parse and layout against the retained result.
8. Follow [workspace validation](README.md#validation-across-phases). Replay CPU and GPU frames at 1× and 1.5×. Report reflow separately from steady scrolling, live row counts and p99 work against 8.33 ms. Check native first presentation and resize.

Phase 23 adds reusable component APIs, styled spans, selection, interactive links and Typora-like editing. Keep the phase 22 source mapping usable across that mode switch.

## Verification

Completed 2026-12-17. [Layout tests](../../../crates/syna/tests/layouts.rs) cover an external algorithm, a reactive custom property, dormant placement, mixed parents, spans, overflow and local clipping. [Reader tests](../../../examples/markdown-window/src/reader.rs) compare pixels to a fresh reader after reflow and a prepend. They exercise long tokens, AccessKit actions and pointer navigation.

Run `cargo run --release -p markdown-window` for the [sample](../../../examples/markdown-window/sample.md). Append `-- path/to/document.md` for a local UTF-8 file. Use Left and Right for headings, Up and Down for lines, Space or Page Down to advance, Page Up to go back and Home or End for the extremes. The outline collapses below 740 logical pixels. The floating arrow returns to the start.

### Measurements

Apple M3 host, release build on parent `78d8a442` with phase 22 changes. Run the reader with `--replay` or `--gpu-replay`. Repeat the fixture ten times, skip the initial frame and scroll 24 logical pixels per frame for 120 frames. Reflow changes width 100 times across 20 widths and includes UI update and extraction. Values below are p50 / p95 / p99 in milliseconds.

| Logical size | Peak mounted rows | CPU with raster | UI through Metal completion | UI reflow |
| --- | ---: | --- | --- | --- |
| 1000 × 760 at 1× | 18 | 2.34 / 2.50 / 2.71 | 2.53 / 3.25 / 3.57 | 0.20 / 0.59 / 0.60 |
| 480 × 600 at 1.5× | 15 | 1.68 / 1.87 / 1.99 | 2.16 / 2.87 / 3.08 | 0.49 / 0.65 / 0.66 |

Two successive Metal runs with the build idle stayed below 8.33 ms at p99. An earlier wide run reached 16.94 ms. Sampled retained frames matched full Metal redraws within one channel level. The native `--smoke` check presented before input at 355 ms and confirmed a second presentation at width 520. Display latency, sustained 120 Hz, hardware cache misses and native screen-reader speech remain unverified. The reader binary used 18,632,720 bytes. CPU replay reached 21,512,192 bytes resident. Width changes measure every block, so timings for this repeated sample do not predict large unique documents.

The counter CPU trace passed. At 100k entities the layout benchmark’s scroll sample moved from 18.17 to 18.25 µs. Chat scroll p99 at 100k messages moved from 234 to 227 µs at 1× and 195 to 187 µs at 1.5×. Reproduce with `cargo bench -p syna-core --bench layout` and `cargo run --release -p list-window -- --replay`.
