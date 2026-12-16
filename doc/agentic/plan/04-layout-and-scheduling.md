# Phase 4 — Dirty worklists, scheduling and cached layout

[Plan](README.md) · [Properties](03-properties.md) · [Incremental computation](../incremental-computation.md)

**Goal** — Update a label inside a viewport, reuse unaffected measurements and suspend processing when work runs out.

See [ADR 0008](../adr/0008-layout-and-scheduling.md) for the crate boundaries, retry policy and host clock contract. Run the [counter](../../../examples/counter/src/main.rs) with `cargo run -p counter`. It submits the same text twice and reports the idle frame alongside the changed frames.

## Implementation steps

1. Build a full layout reference path for a label, a container, a fixed viewport and an adjacent panel. Pass constraints down, return sizes up and let parents position children. Use deterministic text metrics for repeatable comparisons.
2. In `invalidation/dirty` and `invalidation/worklist`, map phase 3 changes to per-pass flags and queues. Deduplicate queued work, validate generations on dequeue and clear the queued bit before processing.
3. Propagate measurement changes up both affected paths after a move. Stop at a boundary only if external size, baseline and intrinsic dependencies permit it. Merge overlapping dirty subtree ranges for inherited style, transforms and clips.
4. Cache measurements by constraints and input revisions. Support repeated measurement under different constraints. Arrange affected children and propagate changed outputs to hit testing, paint, semantics and extraction.
5. In `schedule/scheduler`, start with deterministic serial passes. Drain pending work in dependency order. Handle earlier passes dirtied by later ones and diagnose non-convergence before publication. Let the caller supply events and elapsed time. Return the pending work or next deadline to the caller, which owns waiting and wakeups.
6. Add a scrolling list that materialises the visible range. Use it to compare sparse worklists with a dense scan as the dirty fraction rises.

## Acceptance and measurements

- [x] Compare bounds, scroll translation, clips, hit regions and accessible names with a [full rebuild](../../../crates/syna-core/tests/layout.rs). Keep the adjacent panel cached during an isolated edit.
- [x] Repeat invalidation before and during processing. Skip stale queued handles and timers after slot reuse.
- [x] Diagnose oscillation and observe zero passes at idle.
- [x] Replay a scripted text edit, identical write and timer tick with a manual clock.
- [x] Measure wakeup requests, visits, cache hits and pass times across four workloads.

## Host measurements

Run `cargo bench -p syna-core --bench layout`. The [benchmark](../../../crates/syna-core/benches/layout.rs) records the median frame of seven after warmup on macOS arm64, Rust 1.100.0, optimised bench profile. [Frame results](04-layout-host.csv) include edits, scheduling and output preparation. Pass times include queue overhead. Measurement invalidation runs in the measure pass and constrained measurement runs during arrangement.

| Workload at 100,000 labels | Median | Arranged | Measurements | Cache hits |
| --- | ---: | ---: | ---: | ---: |
| Idle update | 84 ns | 0 | 0 | 0 |
| Edit one label | 5.88 µs | 2 | 2 | 0 |
| Change inherited font size | 242.66 ms | 200,000 | 200,000 | 0 |
| Scroll one row | 14.17 µs | 21 | 2 | 19 |

The first three workloads use one fixed viewport per label. Scrolling uses 100,000 logical rows with 20 live labels. None requested additional wakeups. The idle time measures an explicit host call. Text uses a half-em advance, and extraction reports changed entities for the future renderer.

The [selection comparison](04-selection-host.csv) times only marking and selecting visible rows. A dense flag scan was faster in every sampled case, including 20 dirty rows out of 2,000. The queue also performs deduplication and scheduling. Measure a specialised dense path on real lists before choosing a crossover threshold. The full theme update remains the largest measured cost.
