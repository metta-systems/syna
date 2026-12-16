# Phase 1 — Entity registry and typed storage

[Plan](README.md) · [Storage research](../hierarchical-ecs.md)

**Goal** — Spawn a label, attach text and a marker, query it, then destroy it without letting an old handle reach its replacement.

## Implementation steps

1. Inspect the Syna checkout. If it still has no manifest, create a small Rust library with a headless host example. Start with ordinary Rust collections and a label containing `Count: 0`. Keep the example’s I/O outside the library. See [ADR 0002](../adr/0002-portable-core.md).
2. In `entity` and `registry`, implement allocation, liveness checks, generation advancement and slot reuse. Track component membership so destruction visits each attached store once. Validate identity before indexing a store.
3. Build a flat sparse set as a baseline. Map a slot to a dense position, verify the full handle and repair the moved entry after swap-removal. Once the label works end to end, exercise the same operations with lazily allocated pages and a marker bitset.
4. Expose typed insertion, replacement, lookup, removal and iteration. For a multi-component query, scan the smallest store and probe the others. Limit borrows across structural edits. Expose membership changes for phase 3.
5. On despawn, clear components and markers before recycling the slot. Keep a small reference map keyed by complete handles for the next phase.

## Acceptance and measurements

- [ ] Run the example from a standalone Syna checkout with no display, GPU, OS SDK or sibling repositories.
- [ ] Replay seeded insert, overwrite, remove and despawn sequences against the map. Compare values, membership and query results after each operation.
- [ ] Remove first, middle and last dense rows. Exercise page boundaries, empty pages, marker removal, stale handles and forced generation exhaustion.
- [ ] Compare flat and paged indexes with 256, 512 and 1024 entries per page. Include clustered and scattered rare attributes, direct indexing for hot fields and an archetype baseline for homogeneous data.

**Open decisions for [ADRs](../adr/README.md)** — Who owns the registry and destruction? How are handles scoped and exhausted generations handled? Which storage choices are worth pursuing given the host measurements?
