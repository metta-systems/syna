# Implementation plan and validation

See the [per-phase implementation steps](plan/README.md) and [architecture decision records](adr/README.md).

Build the core around data and explicit inputs. The first demonstration is a headless counter whose text, bounds and invalidations can be inspected after each scripted edit. A host window comes next. Platform integration follows once the prototype shows which services it needs. See [ADR 0002](adr/0002-portable-core.md).

## Host prototype

Phases 1–5 run with a Rust toolchain and this repository alone. Phase 6 adds a host renderer. For a first working example, carry one label through the simplest path in each phase, then expand coverage and compare alternatives.

| Phase | Deliverable | Acceptance tests |
|---|---|---|
| 1 | Generational registry, sparse/paged stores, typed access | Random insert/remove/despawn against reference map; stale IDs; swap repair; marker stores |
| 2 | Ordered forest and traversal cache | Random attach/detach/reparent; cycle rejection; sibling order; subtree ranges vs reference DFS |
| 3 | Property descriptors and tracked mutation | Field-specific invalidation; insert/remove; inheritance overrides; custom metadata; unchanged writes |
| 4 | Dirty worklists, deterministic passes and cached layout | No idle work; repeated invalidation; boundary isolation; compare incremental output with full rebuild |
| 5 | Reactive graph | Conditional subscription replacement; diamonds; cycle diagnostics; deletion; batched writes; unchanged outputs |
| 6 | Retained scene and render thread with proposed wgpu host target | Offscreen and windowed replay, atomic deltas, replay vs snapshot, queue saturation, resource retirement, stalled renderer |

## Later platform integration

[Phase 7](plan/07-vesper-integration.md) ports the demonstrated behaviour to Vesper. Inspect the runtime, allocation, graphics and capability lifetimes at that point. Replay host traces and check multiple clients, placement, resize, embedding, fences and input during animation.

Suggested modules: entity, registry, storage/{sparse_set,paged_array,dense,bitset}, hierarchy/{forest,traversal}, property/{descriptor,registry,resolution}, reactive/{graph,signal,binding}, invalidation/{dirty,worklist}, schedule/{system,scheduler}, transaction. Keep standalone world library a possibility, not a mandatory abstraction before a working UI.

## Benchmarks

Compare flat and paged sparse sets (256/512/1024 entries), archetype ECS and direct indexed hot fields. Measure bytes/entity, peak memory, cache misses where available, allocations, mutation and traversal time. Use 1k/10k/100k entities; vary component density and dirty fraction. Workloads: static tree, one changing label, inherited theme change with overrides, virtual list scrolling, repeated reparenting, bursty input, stalled render thread, window resize, independent animations. Measure p50/p95/p99 input-to-present latency, visited entities, graph nodes/edges, emitted bytes, queue depth, CPU/GPU time and idle wakeups. Compare incremental output against a full recomputation oracle. Collect the host baseline as each mechanism becomes usable. Repeat comparable workloads on Raspberry Pi during phase 7.

## Platform context for phase 7

[ADR 0001](adr/0001-vesper-graphics-api.md) establishes Vesper’s native graphics API, modelled on wgpu. The host prototype can use wgpu directly. A compatibility shim on Vesper is likely but remains tentative.

## Open decisions

- Storage policy, component granularity, hierarchy cache rebuild cost.
- Binding failure semantics and equality policies for future resource types. See [ADR 0007](adr/0007-typed-properties.md) for field resolution.
- Thresholds for dense scans and parallel execution. See [ADR 0008](adr/0008-layout-and-scheduling.md) for layout boundaries and scheduling.
- Visual identity mapping, transaction recovery, resource lifetime and backpressure.

Defer these questions to phase 7.

- Whether Syna should call Vesper directly or use a future wgpu compatibility shim.
- Presentation-state input routing and compositor animation ownership.
- Vesper surface/capability protocol and GPU service integration.

All API sketches and complexity targets are hypotheses. Do not treat them as benchmark results or approved requirements. Record decisions and alternatives in ADRs after inspecting actual code.
