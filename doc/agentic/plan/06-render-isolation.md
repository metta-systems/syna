# Phase 6 — Retained scene and render thread

[Plan](README.md) · [Reactive bindings](05-reactive-bindings.md) · [Render isolation](../render-isolation.md)

**Goal** — Keep the counter responsive while an independent renderer consumes committed updates, stalls and recovers.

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
4. Save the input trace, expected scene and reference frames for [later integration](07-vesper-integration.md). Keep window creation, event translation and GPU submission in the host example and renderer as described in [ADR 0002](../adr/0002-portable-core.md).

## Acceptance and measurements

- [ ] Run the same journal offscreen and in a host window. Check alpha, clipping and painter order against known pixels. Resize, minimise and restore while updating the counter. Verify that idle windows stop submitting work.

- [ ] Replay a recorded journal and compare each committed scene and frame with its reference. Inject an invalid final operation and a missing epoch. Neither may expose a partial scene.
- [ ] Stall the consumer and exhaust each queue limit independently. Continue counter input, resume rendering and verify the final snapshot, ordered commands and bounded memory.
- [ ] Destroy a visual with outstanding GPU and compositor references. Release them in either order and check that reclamation occurs once, after both complete.
- [ ] Record emitted bytes, queue depth, peak pending memory, recovery time and CPU/GPU time where available. Separate host submission timing from display latency.

**Open decisions for [ADRs](../adr/README.md)** — How are visual IDs allocated and retired? Which recovery and credit policies bound memory? What guarantees protect resource lifetimes and animation commands?
