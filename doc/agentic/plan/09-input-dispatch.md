# Phase 9 — Input dispatch and focus

[Roadmap](README.md) · [Scene extraction](08-scene-extraction.md) · [Logical ownership](../adr/0006-logical-forest.md)

**Goal** — Route pointer and keyboard events to a specific control. Clicking empty space leaves the count unchanged.

## Implementation steps

1. Translate [winit events](../../../examples/counter-window/src/main.rs) at the host boundary. Record replayable pointer IDs, positions, buttons, key transitions, modifiers, focus changes and timestamps. Convert physical coordinates to layout units once.
2. Derive hit regions from committed geometry, clips, transforms, visibility and painter order. Resolve overlaps front to back and exclude decorative visuals. Associate each region with its owning entity.
3. Build a logical ancestor path. Dispatch capture, target and bubble phases. Distinguish stopping propagation from cancelling the default action. Validate handles if handlers remove or move nodes.
4. Track pointer capture per pointer and keyboard focus per window. Handle release, cancellation, focus loss, disabled nodes and despawn. Define Tab and Shift+Tab navigation.
5. Replace the global increment handler with a targeted action. Replay the same event trace headlessly and through the window.

## Acceptance and measurements

- [ ] Check phase order and local coordinates in nested, clipped, overlapping and scrolled controls at two display scales.
- [ ] Drag outside a captured control, cancel, then reuse its entity slot. No later input reaches the stale target.
- [ ] Verify keyboard activation, focus traversal, event cancellation and focus loss. Record hit-test visits, dispatch depth and input-to-commit latency.

**Decisions before implementation** — Choose the event API, mutation rules during dispatch, focus policy and which committed geometry to use when the worker lags.
