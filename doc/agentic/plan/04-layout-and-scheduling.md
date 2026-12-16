# Phase 4 — Dirty worklists, scheduling and cached layout

[Plan](README.md) · [Properties](03-properties.md) · [Incremental computation](../incremental-computation.md)

**Goal** — Update a label inside a viewport, reuse unaffected measurements and suspend processing when work runs out.

## Implementation steps

1. Build a full layout reference path for a label, a container, a fixed viewport and an adjacent panel. Pass constraints down, return sizes up and let parents position children. Use deterministic text metrics for repeatable comparisons.
2. In `invalidation/dirty` and `invalidation/worklist`, map phase 3 changes to per-pass flags and queues. Deduplicate queued work, validate generations on dequeue and clear the queued bit before processing.
3. Propagate measurement changes up both affected paths after a move. Stop at a boundary only if external size, baseline and intrinsic dependencies permit it. Merge overlapping dirty subtree ranges for inherited style, transforms and clips.
4. Cache measurements by constraints and input revisions. Support repeated measurement under different constraints. Arrange affected children and propagate changed outputs to hit testing, paint, semantics and extraction.
5. In `schedule/scheduler`, start with deterministic serial passes. Drain pending work in dependency order. Handle earlier passes dirtied by later ones and diagnose non-convergence before publication. Let the caller supply events and elapsed time. Return the pending work or next deadline to the caller, which owns waiting and wakeups.
6. Add a scrolling list that materialises the visible range. Use it to compare sparse worklists with a dense scan as the dirty fraction rises.

## Acceptance and measurements

- [ ] Compare bounds, transforms, clips, hit regions and semantic output against a full rebuild after each edit. Check that the adjacent panel stays cached when the viewport isolates an edit.
- [ ] Repeat invalidation before and during processing. Ensure only the latter schedules a second visit. Despawn and reuse a queued slot without affecting its replacement.
- [ ] Exercise an oscillating pass and verify a useful diagnostic. With no pending work or animations, observe zero scheduled passes and no polling.
- [ ] Replay a scripted text edit, an identical write and a timer tick with a manual clock. Compare the output and requested deadlines across runs.
- [ ] Measure requested wakeups, visited entities, cache hits and pass times for a static tree, a changing label, theme updates and virtual scrolling.

**Open decisions for [ADRs](../adr/README.md)** — Which constraints and outputs define a layout boundary? How should the scheduler handle retries and deferred work? What evidence would justify parallel passes?
