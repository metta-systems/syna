# Phase 1 — Entity registry and typed storage

[Plan](README.md) · [Storage research](../hierarchical-ecs.md)

**Goal** — Spawn a label, attach text and a marker, query it, then destroy it without letting an old handle reach its replacement.

## Implementation steps

1. Inspect the current Syna tree, Metta platform assumptions and Vesper runtime. This checkout has no Rust manifest. Vesper’s `userspace/runtime/src/lib.rs` describes a `no_std` entry point. Identify available allocation, panic handling, clocks and synchronisation before choosing dependencies. Set up the smallest host library and test harness that exercise the storage code.
2. In `entity` and `registry`, implement allocation, liveness checks, generation advancement and slot reuse. Track component membership so destruction visits each attached store once. Validate identity before indexing a store.
3. Build a flat sparse set as a baseline. Map a slot to a dense position, verify the full handle and repair the moved entry after swap-removal. Add lazily allocated pages and a marker bitset with the same membership semantics.
4. Expose typed insertion, replacement, lookup, removal and iteration. For a multi-component query, scan the smallest store and probe the others. Limit borrows across structural edits. Expose membership changes for phase 3.
5. On despawn, clear components and markers before recycling the slot. Keep a small reference map keyed by complete handles for the next phase.

## Acceptance and measurements

- [ ] Replay seeded insert, overwrite, remove and despawn sequences against the map. Compare values, membership and query results after each operation.
- [ ] Remove first, middle and last dense rows. Exercise page boundaries, empty pages, marker removal, stale handles and forced generation exhaustion.
- [ ] Compare flat and paged indexes with 256, 512 and 1024 entries per page. Include clustered and scattered rare attributes, direct indexing for hot fields and an archetype baseline for homogeneous data.

**Open decisions for [ADRs](../adr/README.md)** — Who owns the registry and destruction? How are handles scoped and exhausted generations handled? Which stores justify their memory cost on the target?
