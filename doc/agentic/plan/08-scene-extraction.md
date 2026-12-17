# Phase 8 — Automatic scene extraction

[Roadmap](README.md) · [Text](07-text.md) · [Render ownership](../adr/0010-render-isolation.md)

**Goal** — Remove manual visual allocation and journal construction from the [windowed counter](../../../examples/counter-window/src/counter.rs).

[ADR 0013](../adr/0013-scene-extraction.md) records the ownership and retirement policy. After each successful layout update, pass the world, layout and frame to [Extractor::extract](../../../crates/syna-extract/src/lib.rs). A window expose can re-present the retained image without advancing the scene epoch.

## Implementation steps

1. Define the committed inputs for extraction. Start with arranged bounds, clips, resolved paint, shaped runs and the logical sibling order. Include structural changes that leave geometry unchanged.
2. Build a full-scene reference from a tree walk. Map each entity and visual role to zero or more stable visual IDs. Treat a background and separate font runs as distinct roles.
3. Consume changed and removed outputs after a successful layout update. Emit only required resource loads, creates, edits, moves, reorders, destroys and releases. Keep widget identity separate from visual identity.
4. Retain the authoritative scene on the UI side. Use it for snapshot recovery after rejection. Retry ordered commands under pressure and return destroyed IDs to the allocator after retirement.
5. Express the counter panel, decoration and label with components. Keep explicit test scenes for renderer-level checks.

## Reference trace

Start from the [phase 7 counter](07-reference/counter.csv). Compare each incremental result with a fresh tree walk by visual content and painter order. Check identity separately against the previous commit.

| Edit | Expected result |
| --- | --- |
| Increment, then repeat the write | Only the count changes. The repeat emits no journal. |
| Narrow the window until the two accent rectangles disappear | The heading and count keep their identities even though two earlier visuals disappeared. |
| Switch the heading to mixed scripts | Add fallback runs without renumbering the count or hint. |
| Swap two overlapping siblings with identical bounds | The top pixel changes even when layout reports no geometry change. |
| Stall the worker, remove a label, then reuse its entity slot | The replacement has a new identity. Returning queue credit alone cannot recycle the old visual. |
| Reject an update and recover from a snapshot | The recovered scene matches the UI. Retire only uses confirmed complete, even when scene epochs skip. |

## Acceptance and measurements

- [x] Compare incremental replay with an independent full extraction after edits, reparenting, sibling swaps, clipping, fallback-run changes and entity reuse.
- [x] Verify colour changes preserve IDs, failed commits publish nothing and an idle update emits no journal.
- [x] Stall the worker during removal and recovery. Confirm final pixels, resource lifetimes and painter order. Record visited entities, emitted operations, bytes and extraction time.

## Host verification

On macOS arm64, `cargo run -p counter-window -- --offscreen` passed the retained versus full Metal redraw comparisons and the narrow mixed-script check. The CPU replay matched the unchanged phase 7 fixtures. The `--smoke` run restored the window at 720 × 420 with count 2 and exited cleanly.

The [extraction tests](../../../crates/syna-extract/tests/extraction.rs) compare against a separate logical tree walk. They also stall the worker, reject a removal and recover with a newer snapshot before checking slot reuse. The [counter tests](../../../examples/counter-window/src/counter.rs) compare fallback and reflow against a fresh scene.

## Extraction cost

Run `cargo bench -p syna-extract --bench extract`. [Raw samples by workload](08-extraction-host.csv) were collected with Rust 1.100.0 in the optimised bench profile on the phase 8 working copy based on `2f0469cd`. Each entity is a root with one solid fill. Initial extraction runs once. Other figures are medians of five iterations. The timer covers extraction and applying the delta to the UI scene. It excludes layout, worker replay, rasterisation and presentation.

| 100,000 entities | Visited | Operations | Accounted journal bytes | Time |
| --- | ---: | ---: | ---: | ---: |
| Initial | 100,000 | 100,000 | 14,680,112 | 116.79 ms |
| One colour change | 1 | 1 | 496 | 792 ns |
| 1% colour change | 1,000 | 1,000 | 114,736 | 831.5 µs |
| Idle | 0 | 0 | 0 | 42 ns |

The first implementation spent 45.11 ms on a single edit at this size. Local paint and bounds changes now validate the entire batch before updating in place. Hierarchy changes still revisit the tree. Changes to ordering, transforms, clips or resources still use a staged scene copy. The largest initial journal exceeds the example's 2 MiB queue budget. This benchmark measures extraction only and does not demonstrate delivery of that scene through the example queue.
