# Implementation plan and validation

See the [per-phase implementation steps](plan/README.md) and [architecture decision records](adr/README.md).

Build the core around data and explicit inputs. The first demonstration is a headless counter whose text, bounds and invalidations can be inspected after each scripted edit. A host window comes next. Continue building UI mechanisms on the host under [ADR 0011](adr/0011-host-ui.md). See [ADR 0002](adr/0002-portable-core.md).

## Host prototype

Phases 1–5 run with a Rust toolchain and this repository alone. Phase 6 adds a host renderer. For a first working example, carry one label through the simplest path in each phase, then expand coverage and compare alternatives.

| Phase | Deliverable | Acceptance tests |
|---|---|---|
| 1 | Generational registry, sparse/paged stores, typed access | Random insert/remove/despawn against reference map; stale IDs; swap repair; marker stores |
| 2 | Ordered forest and traversal cache | Random attach/detach/reparent; cycle rejection; sibling order; subtree ranges vs reference DFS |
| 3 | Property descriptors and tracked mutation | Field-specific invalidation; insert/remove; inheritance overrides; custom metadata; unchanged writes |
| 4 | Dirty worklists, deterministic passes and cached layout | No idle work; repeated invalidation; boundary isolation; compare incremental output with full rebuild |
| 5 | Reactive graph | Conditional subscription replacement; diamonds; cycle diagnostics; deletion; batched writes; unchanged outputs |
| 6 | Retained scene and render thread with Vello and vello_cpu | Offscreen and windowed replay, atomic deltas, replay vs snapshot, queue saturation, resource retirement, stalled renderer |

## Host UI foundations

Extend the interactive counter through six milestones. Keep the existing headless example usable. The final demonstration uses the public UI API for a responsive, animated counter with increment and reset buttons, keyboard focus and pointer input. Compare CPU and GPU replay using the same scripted actions.

| Phase | Deliverable | Acceptance tests |
|---|---|---|
| [7. Text shaping and measurement](plan/07-text.md) | Measure and render shared glyph runs with font fallback | Mixed scripts, wrapping, cache invalidation and CPU/GPU placement |
| [8. Scene extraction](plan/08-scene-extraction.md) | Generate retained visuals from committed components | Full extraction comparison, stable IDs, ordering and recovery |
| [9. Input dispatch](plan/09-input-dispatch.md) | Route pointer and keyboard events to focused or captured controls | Hit testing, propagation, cancellation and focus traversal |
| [10. Widgets](plan/10-widgets.md) | Compose a bound label, buttons and a container through public APIs | Single activation, disabled state, semantics and teardown |
| [11. Flexible layout](plan/11-flexible-layout.md) | Resize rows and columns with padding, gaps, alignment and flexible children | Wrapping, min/max limits, rounding and incremental layout |
| [11.1. Window sizing](plan/11.1-window-sizing.md) | Derive client sizes from the root layout | Initial bounds, dynamic changes and undersized surfaces |
| [12. Animation](plan/12-animation.md) | Animate interaction feedback and return to idle | Deterministic easing, interruption, input during motion and wakeups |

## Benchmarks

Compare flat and paged sparse sets (256/512/1024 entries), archetype ECS and direct indexed hot fields. Measure bytes/entity, peak memory, cache misses where available, allocations, mutation and traversal time. Use 1k/10k/100k entities; vary component density and dirty fraction. Workloads: static tree, one changing label, inherited theme change with overrides, virtual list scrolling, repeated reparenting, bursty input, stalled render thread, window resize, independent animations. Measure p50/p95/p99 input-to-present latency, visited entities, graph nodes/edges, emitted bytes, queue depth, CPU/GPU time and idle wakeups. Compare incremental output against a full recomputation oracle. Collect the host baseline as each mechanism becomes usable.

## Decisions and deferred work

Each milestone lists choices to resolve before implementation. Record accepted crate boundaries, APIs and policies in the [ADR index](adr/README.md). Treat Parley and the proposed `syna-text` crate as candidates for phase 7.

[Vesper integration](plan/phase-some-day-later.md) is unscheduled. Preserve the host traces for later comparison on Raspberry Pi. Revisit native graphics and the possible wgpu shim under [ADR 0001](adr/0001-vesper-graphics-api.md) alongside surface lifetimes, placement, embedding and compositor animation ownership.
