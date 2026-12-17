# Phase 8 — Automatic scene extraction

[Roadmap](README.md) · [Text](07-text.md) · [Render ownership](../adr/0010-render-isolation.md)

**Goal** — Remove manual visual allocation and journal construction from the [windowed counter](../../../examples/counter-window/src/counter.rs).

## Implementation steps

1. Define the committed inputs for extraction. Start with arranged bounds, clips, resolved paint, shaped runs and the logical sibling order. Include structural changes that leave geometry unchanged.
2. Build a full-scene reference from a tree walk. Map each entity and visual role to zero or more stable visual IDs. Treat a background and separate font runs as distinct roles.
3. Consume changed and removed outputs after a successful layout update. Emit only required resource loads, creates, edits, moves, reorders, destroys and releases. Keep widget identity separate from visual identity.
4. Retain the authoritative scene on the UI side. Use it for snapshot recovery after rejection. Retry ordered commands under pressure and return destroyed IDs to the allocator after retirement.
5. Express the counter panel, decoration and label with components. Keep explicit test scenes for renderer-level checks.

## Acceptance and measurements

- [ ] Compare incremental replay with an independent full extraction after edits, reparenting, sibling swaps, clipping, fallback-run changes and entity reuse.
- [ ] Verify colour changes preserve IDs, failed commits publish nothing and an idle update emits no journal.
- [ ] Stall the worker during removal and recovery. Confirm final pixels, resource lifetimes and painter order. Record visited entities, emitted operations, bytes and extraction time.

**Decisions before implementation** — Choose the extraction module or crate, component-to-visual mapping, ordering rules and the retirement acknowledgement path.
