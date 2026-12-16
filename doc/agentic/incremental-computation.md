# Incremental computation and scheduling

Three dependency mechanisms: structural (hierarchy), static (property/type invalidation rules), dynamic (explicit reactive graph). Do not materialise every layout, transform or inheritance edge in a graph. Use explicit graph edges for application bindings and genuinely dynamic dependencies.

![Dependencies](illustrations/dependencies.svg)

```mermaid
flowchart TD
  T[Text] --> S[Shape text]
  F[Font size / family] --> S
  S --> M[Intrinsic size]
  S --> G[Glyph geometry]
  M --> L[Parent layout]
  G --> X[Render extraction]
```

```rust
struct DependencyGraph { nodes: Arena<DependencyNode>, edges: Arena<DependencyEdge> }
struct DependencyNode {
    kind: NodeKind,
    revision: u64,
    state: EvaluationState,
    inputs: EdgeList,
    subscribers: EdgeList,
}
enum NodeKind { Source(PropertyKey), Signal(SignalId), Computation(ComputationId) }
```

Use compact edge handles and small adjacency lists. Reads during binding evaluation record dependencies; replace subscriptions after successful evaluation, including conditional branches. On deletion remove both directions and invalidate dependent readers. Define missing-source behavior. Push potential staleness, pull computation when needed; validate upstream before reading downstream. Compare outputs and suppress unchanged notifications. Eagerly demand observable sinks (layout, visible properties, semantics) so lazy evaluation does not leave visible state stale. Batch writes, prevent intermediate publication; detect cycles using evaluating state, report path. Pure bindings should not mutate the world. Avoid fixed-point semantics initially.

```rust
world.bind(label, Text::VALUE, move |cx| {
    if cx.read(show_details) { cx.read(detailed_text) }
    else { cx.read(summary_text) }
});
```

```mermaid
flowchart TD
  A[A] --> B[B = A * 2] & C[C = A * 3]
  B & C --> D[D = B + C]
```

Diamond: D must see consistent revisions of B and C. Revisions alone do not ensure consistency; evaluation order and transaction semantics matter.

## Dirty queues

Flags: STYLE, TEXT, MEASURE, ARRANGE, TRANSFORM, CLIP, PAINT, HIT_TEST, SEMANTICS, EXTRACT. Per-pass worklists deduplicate by flags; clear the queued bit before processing so re-invalidation is not lost. Validate entity generations on dequeue. Distinguish invalidation from actual output change.

```rust
fn invalidate(&mut self, e: Entity, flags: Dirty) {
    let current = &mut self.dirty[e.index()]; // validate e first
    let newly_dirty = flags & !*current;
    *current |= flags;
    self.queues.enqueue(e, newly_dirty);
}
```

Font size: style/text/measure, then arrange/paint/hit/extract only as needed. Background: style/paint/extract. Translation: transform/hit/extract. Tooltip: tooltip consumer, no render until visible. Opacity: extract, plus hit/semantics if policy depends on it.

Upward invalidation walks ancestors to a layout boundary or already-marked ancestor. Downward invalidation records subtree roots, merges overlapping ranges and traverses later; stop inherited property propagation at an override only when safe. A dirty subtree root is cheap to enqueue, not necessarily cheap to process.

## Layout

```rust
struct LayoutCache {
    constraints: Constraints,
    measured_size: Size,
    bounds: Rect,
    revision: u64,
}
fn measure(cx: &mut LayoutContext, e: Entity, constraints: Constraints) -> Size {
    if let Some(size) = cx.cached_measure(e, constraints) { return size; }
    let size = cx.measure_node(e, constraints);
    cx.cache_measure(e, constraints, size);
    size
}
```

Cache by constraints and relevant input revisions. A parent can request multiple child measurements. Parent sizing depends on child results, so layout is specialised recursive processing, not a flat query or merely reverse preorder. Explicit layout boundaries isolate fixed external dimensions; ensure baseline/intrinsic-size dependencies do not escape the boundary. Reuse unchanged child measurements; unchanged output size can suppress further propagation where safe. Virtualise lists rather than create all rows.

![Scheduler](illustrations/scheduler.svg)

```mermaid
flowchart TD
  A[Events / mutations] --> B[Resolve properties]
  B --> C[Text shaping] --> D[Measure / arrange] --> E[Spatial propagation]
  E --> H[Hit testing] & P[Paint] & S[Semantics]
  H & P & S --> X[Extract committed delta] --> Z[Sleep]
```

Pass graph is a dependency order, not a mandatory full traversal. Process only worklists. If a later pass dirties an earlier pass, repeat safely before commit or defer under an explicit policy; detect non-convergence. Start single-threaded deterministic UI scheduling. Later parallelise independent text shaping and pure computations with declared access sets. Event-driven, reactive and continuous (active animation) systems are distinct. No polling when idle; wake on event, timer, feedback or mutation.

## Complexity targets

Property read O(1) excluding evaluation; mutation/enqueue amortised O(1) excluding propagation; upward O(depth); subtree marking amortised O(1), processing O(subtree size); graph propagation O(affected nodes + edges), excluding computation; extraction O(changed visuals + operations); rebuild traversal O(N). Dense scan may outperform worklist at high dirty density; benchmark threshold. A 1% dirty population in 100k entities means 1k initial visits instead of 100k, not a measured 100x speedup.

Reading: [Salsa](https://github.com/salsa-rs/salsa), [Adapton](https://github.com/Adapton/adapton.rust), [Leptos reactive graph](https://github.com/leptos-rs/leptos/tree/main/reactive_graph), [Taffy](https://github.com/DioxusLabs/taffy), [Slint](https://github.com/slint-ui/slint).
