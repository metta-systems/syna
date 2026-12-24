# Phase 20 — Rich painting

[Roadmap](README.md#validation-across-phases) · [Retained rendering](../adr/0010-render-isolation.md) · [Extraction](../adr/0013-scene-extraction.md) · [Input](../adr/0014-input-dispatch.md) · [Markdown demo](../adr/0025-markdown-demo.md)

## Accepted design

See [ADR 0026](../adr/0026-rich-painting.md). Use `syna::paint` for portable shapes, strokes and brushes. Set `PaintStyle::LAYERS` in back-to-front order and `PaintStyle::SHAPE_CLIP` on a subtree root.

## Implementation steps

1. Capture host baselines. Record build profile, executable sizes, startup and peak memory for the existing examples. Keep a plain rectangle workload to detect added costs.
2. Validate local geometry, colors, gradient endpoints, stroke widths and shadow parameters. Exercise rounded rectangles, line and Bézier segments, linear and radial gradients, borders and soft box shadows. Reject malformed or nonfinite input before publication.
3. Extract stable visuals in painter order. Keep decorations separate from layout bounds. Use conservative ink bounds for strokes and blur. Invalidate old and new ink when an effect moves, changes or disappears.
4. Extend transaction accounting and bounded staging for variable payloads. Test a path larger than the queue limit, interruption, rejection and snapshot recovery. No partial scene may become visible.
5. Apply ancestor clips consistently to translated content, images, text and pointer targeting. Test nested clips, transparent corners, holes where supported and removal of a clip.
6. Render the same scene through vello_cpu and Vello. Keep the solid rectangle fast path. Exercise a document fixture with a code panel, quote bar and clipped illustration. Use fixed content until the Markdown parser decision in phase 22.
7. Replay insertion, edits and removal at 1× and 1.5×. Compare incremental and full frames within each backend, then compare coverage and sampled colors across backends with documented antialiasing tolerance. Check for stale shadow pixels outside layout bounds.
8. Run [workspace validation](README.md#validation-across-phases). Report frame percentiles against 8.33 ms, transaction bytes and baseline changes. Keep affine transforms and group opacity for phase 21.

## Before implementation

Apple M3, macOS arm64, parent revision `98f8db71`. Built both window examples together with `cargo build --offline --release -p list-window -p counter-window`. One native run each using `/usr/bin/time -l target/release/<example> --smoke`. These are reference observations, not statistical thresholds.

| Example | Binary bytes | Maximum RSS bytes | Peak footprint bytes | First presentation |
| --- | ---: | ---: | ---: | --- |
| counter-window | 18,595,008 | 124,239,872 | 352,633,816 | Epoch 1, elapsed time unavailable |
| list-window | 18,390,352 | 127,860,736 | 379,814,896 | 203.0 ms |

Both smoke tests passed. The counter reported a 60 Hz display, so use offscreen GPU completion timings to assess the 8.33 ms work budget separately.

## Results

Run `cargo run --offline --release -p list-window --example painting` for the [fixed document](../../../examples/list-window/examples/painting.rs). Inspect `target/document-1.png` and `target/document-1.5.png`. Append `-- --gpu` for offscreen GPU comparisons and timing.

The CPU rendered the incrementally updated scene and an independent fresh extraction pixel-identically. Retained Metal frames agreed with full redraws within one channel level. Across backends at most 0.051% of pixels differed by more than 12 levels in any channel. The test allows fewer than 0.1% to accommodate antialiasing. It covers insertion, changes, clip replacement, removal and the last moving shadow frame.

On the same Apple M3, 100 release-mode panel updates, including UI work, scene application and offscreen GPU completion, gave the following timings. The first update restores the panel. Subsequent updates move the shadow. Readback and presentation are excluded.

| Scale | p50 | p95 | p99 |
| --- | ---: | ---: | ---: |
| 1× | 1.054 ms | 1.325 ms | 1.651 ms |
| 1.5× | 0.906 ms | 0.988 ms | 1.069 ms |

The first document transaction charged 314,440 bytes including the font. A shadow-only update charged 600 bytes. The chat scroll replay measured 2.596 ms and 2.262 ms p99 respectively. These workloads fit 8.33 ms. The display was limited to 60 Hz.

`cargo bench -p syna-extract --bench extract` visited one entity and emitted one 496-byte transaction for a solid edit at 1k, 10k and 100k entities. Five-run extraction medians were 1.54, 1.71 and 0.54 µs. Initial extraction of 100k visible rectangles took 70.3 ms. This bulk case still exceeds one frame. Tests also cover nested translated clips with a hole, subpixel strokes, old and new shadow extents, bitmap clipping, and restarting an interrupted 1 KiB transfer with a 4,000-segment path and clip.

### Native checks after implementation

| Example | Binary bytes (change) | Maximum RSS bytes | Peak footprint bytes | First presentation |
| --- | ---: | ---: | ---: | --- |
| counter-window | 18,686,896 (+91,888) | 127,025,152 | 357,778,392 | Elapsed time unavailable |
| list-window | 18,462,992 (+72,640) | 129,187,840 | 384,238,600 | 191.6 ms |

One run per example. Both native smoke checks completed. Workspace build, 128 tests, formatting and Clippy with warnings denied passed. Allocation counts and hardware cache misses were unavailable.

### Independent damage verification

**Complete.** Run `cargo test --release -p list-window --example painting` for the CPU regression and `cargo run --release -p list-window --example painting -- --gpu` for offscreen Metal. The CPU test also runs with workspace tests.

At each scale the [fixture](../../../examples/list-window/examples/painting.rs) changes, removes and restores each layer separately while leaving its neighbors fixed. It covers the shadow, linear gradient, border stroke, quote bar, radial gradient, sun and both Bézier ridges. Separate frames replace and remove the subtree clip. Each mutation must visibly change pixels. Every changed pixel must lie within the reported damage rectangles including the backend’s one-pixel antialias fringe. This catches stale ink outside the new bounds.

The release replay on Apple M3 passed 36 checkpoints per scale, including the existing transform checks. CPU frames matched fresh extraction byte for byte. Retained Metal matched full Metal redraws exactly. The largest CPU versus Metal differences above 12 channel levels were 73 of 278,400 pixels at 1× and 262 of 626,400 at 1.5×. Both stayed below the original 0.1% limit.

Removing the quadratic ridge exposed a high-contrast cubic edge. With the original single cubic, 363 pixels exceeded 12 levels at 1× despite exact retained redraws. The fixture now uses Kurbo to split the same curve into 64 exact cubic segments. This increased the initial transaction from 314,440 to 317,968 bytes. A shadow edit still costs 600 bytes. The change is confined to the fixture. The two rasterizers can still differ on long curves.
