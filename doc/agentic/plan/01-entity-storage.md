# Phase 1 — Entity registry and typed storage

[Plan](README.md) · [Storage research](../hierarchical-ecs.md)

**Goal** — Spawn a label, attach text and a marker, query it, then destroy it without letting an old handle reach its replacement.

## Implementation steps

1. **Complete.** Run `cargo run -p counter` from the workspace root. The [headless example](../../../examples/counter/src/main.rs) prints `Count: 0` and `Count: 1` once each, even though it writes the second value twice. The [core library](../../../crates/syna-core/src/lib.rs) owns the label text and the example handles I/O. See [ADR 0002](../adr/0002-portable-core.md) and [ADR 0003](../adr/0003-cargo-workspace.md).
2. [World](../../../crates/syna-world/src/lib.rs) now owns entity allocation, liveness checks, generation advancement, reuse and retirement. See [ADR 0004](../adr/0004-entity-lifetime.md).
3. Build a flat sparse set as a baseline. Map a slot to a dense position, verify the full handle and repair the moved entry after swap-removal. Once the label works end to end, exercise the same operations with lazily allocated pages and a marker bitset.
4. Expose typed insertion, replacement, lookup, removal and iteration. Validate identity before indexing a store. Track membership on insertion and removal so destruction visits each attached store once. For a multi-component query, scan the smallest store and probe the others. Limit borrows across structural edits. Expose membership changes for phase 3.
5. On despawn, clear components and markers before recycling the slot. Keep a small reference map keyed by complete handles for the next phase.

## Acceptance and measurements

- [x] Run the example using the host Rust toolchain without a display, GPU, Vesper SDK or dependencies on sibling repositories.
- [ ] Replay seeded insert, overwrite, remove and despawn sequences against the map. Compare values, membership and query results after each operation.
- [ ] Remove first, middle and last dense rows. Exercise page boundaries, empty pages, marker removal, stale handles and forced generation exhaustion.
- [ ] Compare flat and paged indexes with 256, 512 and 1024 entries per page. Include clustered and scattered rare attributes, direct indexing for hot fields and an archetype baseline for homogeneous data.

**Open decisions for [ADRs](../adr/README.md)** — Which storage choices are worth pursuing given the host measurements?
