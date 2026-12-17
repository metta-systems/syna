# Phase 6 — Retained scene and render thread

[Plan](README.md) · [Reactive bindings](05-reactive-bindings.md) · [Render isolation](../render-isolation.md)

**Goal** — Keep the counter responsive while an independent renderer consumes committed updates, stalls and recovers.

[ADR 0010](../adr/0010-render-isolation.md) records ownership, credits and lifetime decisions. The [scene](../../../crates/syna-scene/src/lib.rs) carries positioned glyphs and immutable font bytes. The [worker](../../../crates/syna-render/src/lib.rs) applies transactions before calling the [Vello renderer](../../../crates/syna-wgpu/src/lib.rs).

## Run on the host

- `cargo run -p counter-window` opens the interactive counter. Click or press Space to increment. Escape closes it.
- `cargo run -p counter-window -- --cpu` exercises vello_cpu without requesting a GPU. The example still links both backends.
- `cargo run -p counter-window -- --offscreen` checks CPU and GPU pixels, then compares each retained GPU frame byte for byte with a full redraw.
- `cargo run -p counter-window -- --smoke` increments, resizes, minimises, increments again, restores and exits.
- `cargo run -p counter-window -- --record` writes CPU references under `target/`. Compare with the [input and label trace](06-reference/counter.csv), [initial frame](06-reference/counter-1.png) and [updated frame](06-reference/counter-2.png) before replacing them.

## Implementation steps

1. Replay the phase 5 counter trace in memory and extract a complete reference scene from resolved UI output. Map each widget to zero or more stable visual IDs. Start with the label’s glyph run, background, transform, clip and sibling order.
2. In `transaction`, journal immutable deltas with base and target epochs. Include create, destroy, reparent, reorder, property edits and resource operations. Specify who owns each payload through retirement.
3. First apply the journal synchronously in memory so scene replay runs without a GPU. Then move the same consumer to a host worker with exclusive ownership of its scene. Validate the base epoch and all operations before atomic publication. On mismatch or rejection, retain the last valid scene and recover from an authoritative snapshot.
4. Prototype the [wgpu host target](#wgpu-host-target). Preserve painter order and clipping when batching. Include old and new bounds, filter expansion and newly exposed regions in damage. Compare incremental frames with complete redraws.
5. Limit queued transactions and bytes. Return credits as epochs are applied. Keep processing input during stalls. Bound pending edits and coalesce only unobserved writes. Preserve structural, animation and resource ordering across recovery.
6. Track application, GPU submission, presentation and retirement separately. Use actual host GPU completion for resource retirement and simulate delayed compositor release separately. Retain resources until all relevant uses finish.

## wgpu host target

1. Keep the scene, journal and layout independent of platform types. Put wgpu device, queue, pipelines, textures and submission tracking in the host renderer. Keep the headless example runnable with the graphics dependencies disabled.
2. Render the counter into a persistent offscreen texture. Draw the background, clipped glyphs and overlapping translucent rectangles. Read back selected frames for comparison with a fresh full redraw. Keep readback outside the timed presentation path.
3. Add a windowed host example using winit and wgpu. Forward input and size changes to the UI owner. Present the retained image on redraw, skip zero-sized windows and rebuild size-dependent targets on restore. Force a full repaint after recreation.
4. Save the input trace, expected scene and reference frames for [later integration](phase-some-day-later.md). Keep window creation, event translation and GPU submission in the host example and renderer as described in [ADR 0002](../adr/0002-portable-core.md).

## Replay baseline

Run `cargo run --offline -p counter` at 320 × 48. The direct and bound paths agree on these label bounds at the origin.

| Input | Text | Size | Expected renderer behaviour |
| --- | --- | --- | --- |
| Initial commit | Count: 0 | 72 × 18 | Draw the entire target |
| Move to the sidebar and increment | Count: 1 | 64 × 16 | Repaint the old footprint, including the exposed right and bottom strips |
| Repeat the same write | Count: 1 | 64 × 16 | No new scene work or GPU submission while the surface remains valid |

For a recovery check, reject the second update by appending an invalid operation. Verify that both the scene and pixels still match the first row. Recover from the latest UI snapshot even if the only subsequent input is the idle third row. A restored surface must also redraw the second row without another counter edit.

## Acceptance and measurements

- [x] Run the same journal offscreen and in a host window. Check alpha, clipping and painter order against known pixels. Resize, minimise and restore while updating the counter. Verify that idle windows stop submitting work.

- [x] Replay a recorded journal and compare each committed scene and frame with its reference. Inject an invalid final operation and a missing epoch. Neither may expose a partial scene.
- [x] Stall the consumer and exhaust each queue limit independently. Continue counter input, resume rendering and verify the final snapshot, ordered commands and bounded memory.
- [x] Destroy a visual with outstanding GPU and compositor references. Release them in either order and check that reclamation occurs once, after both complete.
- [x] Record emitted bytes, queue depth, peak pending memory, recovery time and CPU/GPU time where available. Separate host submission timing from display latency.

## Host results

Phase 6 working copy based on `08f2f43c`, macOS arm64, Rust 1.100.0, debug profile, Vello 0.12.1, wgpu 30.0.2 and vello_cpu 0.1.0. A single 640 × 360 replay produced the following diagnostic samples.

| Frame | Accounted journal bytes | CPU raster | GPU encoding, submission and wait |
| --- | ---: | ---: | ---: |
| Initial, including font | 310,988 | 89.07 ms | 22.38 ms |
| Increment | 592 | 85.96 ms | 5.88 ms |
| Repeated input | 0 | skipped | skipped |

The GPU column includes host work and excludes readback. GPU timestamps and display latency were unavailable. Both retained frames matched full redraws. The window restored at 720 × 420 with count 2 and exited cleanly.

The [stall tests](../../../crates/syna-render/tests/replay.rs) independently saturated two transactions and a 320-byte budget. Peak accounted queue usage was 320 bytes with 160 bytes pending across 998 coalescible writes. The interactive example allows 2 MiB queued and at most one additional journal of up to 2 MiB. Accounting includes operation capacity and referenced payloads, excluding allocator overhead. One single-visual snapshot recovery took 18.83 µs.

## Limits

The prototype stages a scene clone for atomicity. Vello rasterises a full scratch image and copies damaged regions into the persistent texture. Only translation, rectangular clips, solid fills and simple Latin glyph runs are implemented. The worker passes ordered animation commands to its consumer without an animation engine. GPU completion uses a blocking device poll on the worker. Compositor release is simulated one submission later. Native Vesper presentation and CPU performance remain [deferred integration](phase-some-day-later.md) work.
