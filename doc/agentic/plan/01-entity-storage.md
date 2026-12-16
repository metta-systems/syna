# Phase 1 — Entity registry and typed storage

[Plan](README.md) · [Storage research](../hierarchical-ecs.md)

**Goal** — Spawn a label, attach text and a marker, query it, then destroy it without letting an old handle reach its replacement.

## Implementation steps

1. **Complete.** Run `cargo run -p counter` from the workspace root. The [headless example](../../../examples/counter/src/main.rs) prints `Count: 0` and `Count: 1` once each, even though it writes the second value twice. The [core library](../../../crates/syna-core/src/lib.rs) owns the label text and the example handles I/O. See [ADR 0002](../adr/0002-portable-core.md) and [ADR 0003](../adr/0003-cargo-workspace.md).
2. [World](../../../crates/syna-world/src/lib.rs) now owns entity allocation, liveness checks, generation advancement, reuse and retirement. See [ADR 0004](../adr/0004-entity-lifetime.md).
3. [Component stores](../../../crates/syna-world/src/storage.rs) support flat and paged sparse indexes with swap-removal repair, plus marker bitsets. See [ADR 0005](../adr/0005-component-storage.md).
4. `World` supports typed insertion, replacement, lookup, removal and iteration. `query_pair` scans the smaller population. The counter uses a label and visibility marker. Exposing membership changes to property consumers remains for phase 3.
5. Despawn clears each attached store before recycling the slot. The [reference replay](../../../crates/syna-world/tests/storage.rs) checks the result after every operation.

## Acceptance and measurements

- [x] Run the example using the host Rust toolchain without a display, GPU, Vesper SDK or dependencies on sibling repositories.
- [x] Replay seeded insert, overwrite, remove and despawn sequences against the map. Compare values, membership and query results after each operation.
- [x] Remove first, middle and last dense rows. Exercise page boundaries, empty pages, marker removal, stale handles and forced generation exhaustion.
- [x] Compare flat and paged indexes with 256, 512 and 1024 entries per page. Include clustered and scattered rare attributes, direct indexing for hot fields and an archetype baseline for homogeneous data.

## Host results

Run `cargo test -p syna-world` for the registry and storage checks. Two seeds × two index policies × 1,500 mutations exercise 130 live handles. A separate registry test forces generation exhaustion.

Run `cargo bench -p syna-world --bench storage` to print the [benchmark](../../../crates/syna-world/benches/storage.rs) as CSV. The [first run](01-storage-host.csv) used the phase 1 implementation at `241c2df08b4a`, Rust 1.100.0 and the optimised bench profile on macOS arm64. CPU model and cache misses were unavailable.

At 100,000 entities with one 64-bit component, these are retained heap bytes per world entity and median time to replace each populated value.

| Index | Fully populated | Last 1,000 slots | Every 100th slot | Full replacement, ns/value |
| --- | ---: | ---: | ---: | ---: |
| Flat | 140.16 | 58.67 | 54.89 | 19.51 |
| 256 per page | 139.00 | 50.92 | 54.83 | 20.72 |
| 512 per page | 138.97 | 50.87 | 54.80 | 20.93 |
| 1,024 per page | 138.95 | 50.86 | 54.78 | 20.94 |

Paging helped when the occupied slots clustered near the end. Scattering the same number of values touched nearly every page. Flat vector capacity also depends on insertion order. The flat store was fastest for replacements in this run. Keep the existing default while gathering workloads with more component types.

The fully populated flat case made 100,067 setup allocations. Each occupied slot grows a separate membership vector on first insertion. Measure a small inline membership representation before choosing one.

### Reading the CSV

- `sparse-0` means flat. Other suffixes give the page size. Counts cover 1k, 10k and 100k entities. Each timed sample repeats a pass to reach at least 100k operations. Times are medians of seven samples after warmup.
- Writes replace every value or every hundredth populated value, starting at the first. Reads sum all populated values sequentially. The dirty percentage describes the write stride only. Small populations round up to one write.
- Heap counters measure requested bytes, including the registry and handle vector for Syna. Peak includes temporary growth during setup. These figures exclude allocator overhead and process memory outside setup.
- Direct indexing and a single homogeneous archetype table measure raw storage costs. The latter uses a row lookup, an entity column and a value column. Neither baseline implements Syna’s lifecycle checks or dynamic component registration. They give a lower bound for comparison with hot fields. A full third-party ECS comparison and target measurements remain open.

**Open decisions for [ADRs](../adr/README.md)** — Which storage choices are worth pursuing given the host measurements?
