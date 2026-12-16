# 04 — Hierarchical Reactive ECS: detailed design

Reconstructed from the detailed conversation; assembled from the architecture sections with additional discussion below. Not a verbatim transcript.


# Hierarchical reactive ECS

ECS is the database, hierarchy is an index, reactivity is an incremental query engine. Component membership, hierarchy and dependencies share identity but use specialised storage.

![Storage architecture](../illustrations/storage.svg)

```mermaid
flowchart TD
  E[Generational entity registry] --> S[Typed component stores]
  E --> H[Ordered forests]
  E --> G[Dynamic dependency graph]
  S --> Q[Dirty worklists and scheduler]
  H --> Q
  G --> Q
  Q --> J[Extraction journal]
```

```rust
struct World {
    entities: EntityRegistry,
    components: ComponentRegistry,
    hierarchy: HierarchyStore,
    dependencies: DependencyGraph,
    invalidation: InvalidationQueues,
    journal: ChangeJournal,
}
#[repr(transparent)]
struct Entity(NonZeroU64); // generation:32, index:32
struct SparseSet<T> {
    sparse: PagedArray<u32>,
    entities: Vec<Entity>,
    values: Vec<T>,
}
```

Use nonzero encoding and retire slots on generation wrap (or define another safe wrap policy). Validate full generation on lookup. Registry tracks component membership for destruction; small inline mask with overflow or compact type list. Sparse lookup uses sentinel for absence, verifies dense entity, swap-removal repairs moved index. Insert amortised O(1), remove and lookup O(1), iteration O(population of store). Multi-type queries scan smallest store and probe others. Do not retain references across structural mutation.

## Hybrid storage

Dense direct-indexed hot fields for hierarchy and dirty flags; sparse sets for text and animation; paged sparse sets for rare metadata; bitsets for markers. At 100k entities and 200 types, flat u32 sparse indexes cost 80 MB (~76 MiB). Benchmark pages of 256/512/1024 entries; page fragmentation can still be costly when rare attributes are scattered. Archetypes are worth comparing for homogeneous render objects; sparse storage is a hypothesis, not a measured win.

![Sparse set](../illustrations/sparse-set.svg)

```mermaid
flowchart LR
  I[Entity index 7] --> S[Sparse slot 7 = 1]
  S --> D[Dense entity 7 at position 1]
  D --> V[Component value Blue]
```

## Ordered forests

```rust
struct HierarchyNode {
    parent: Option<Entity>,
    first_child: Option<Entity>,
    last_child: Option<Entity>,
    prev_sibling: Option<Entity>,
    next_sibling: Option<Entity>,
}
struct TraversalEntry {
    entity: Entity,
    depth: u32,
    subtree_end: u32,
}
struct TraversalIndex {
    preorder: Vec<TraversalEntry>,
    positions: PagedArray<u32>,
}
```

Native attach/detach/reparent/reorder operations preserve reciprocal links, sibling order, unique parent and acyclicity. Splicing O(1) with known neighbours, excluding validation and index updates; cycle check O(depth). Define destruction policy explicitly (recursive ownership vs detach for non-owning trees). Reparent invalidates old/new layout ancestors, inherited style, transforms, clipping, hit testing and extraction as appropriate.

![Hierarchy and preorder](../illustrations/hierarchy.svg)

```mermaid
flowchart TD
 A --> B & E
 B --> C & D
 E --> F
```

Preorder `[A,B,C,D,E,F]`; subtree B = `[1,4)`. Parent-first preorder, descendant-first reverse preorder (not necessarily exact sibling-preserving postorder). Rebuild once after structural batch, O(N). Never use stale positions; version index or require rebuild before access. Subtree interval lookup O(1) when valid. Later investigate chunked sequences or ropes if structural edits dominate; avoid link-cut trees initially.

Logical, layout, visual and semantic hierarchy kinds can share infrastructure, with optional divergent edges. Separate ownership from non-owning relationships. Flattened IDs improve traversal but component lookups can still scatter; measure locality.

## Behavior

```rust
let button = world.spawn((Button, Layout::default(), Focusable,
    Interaction::default(), Command::new(SaveDocument)));
world.entity_mut(button).insert((Tooltip("Save document".into()), Draggable));
```

Systems interpret capabilities independently. Keep escape hatch for complex controls such as editors. Controlled mutation is required for invalidation; arbitrary mutable component access must conservatively invalidate or use a tracked guard. See property-system and incremental-computation.

Reading: [Shipyard](https://github.com/leudz/shipyard), [hecs](https://github.com/Ralith/hecs), [Bevy ECS](https://docs.rs/bevy_ecs), [Flecs](https://github.com/SanderMertens/flecs), [Xilem](https://github.com/linebender/xilem).

# Typed properties and metadata

Components store related data; properties address individual fields; signals are independently observable values. Attached properties such as GridPlacement, Tooltip, Draggable and AutomationId are ordinary typed components interpreted by independent systems. Custom attributes need not modify widget types.

```rust
#[derive(Component, Properties)]
struct TextStyle {
    #[property(inherit, affects(TEXT, MEASURE, PAINT))]
    size: f32,
    #[property(inherit, affects(PAINT))]
    color: Color,
    #[property(inherit, affects(TEXT, MEASURE, PAINT))]
    weight: FontWeight,
}
struct Property<C, T> {
    id: PropertyId,
    read: fn(&C) -> &T,
    write: fn(&mut C, T),
    invalidates: Dirty,
}
struct PropertyKey { entity: Entity, property: PropertyId }
world.set(label, TextStyle::SIZE, 18.0);
```

Descriptors carry type identity, defaults, inheritance, validation, equality policy and invalidation rules. Group related fields for locality rather than allocate a component per property. Register IDs at runtime; do not use process-local IDs as wire or persistence schema. Component insertion/removal also changes property availability and must invalidate readers. Whole-component edits need tracked guards or conservative field invalidation. Define equality for floats, NaNs and resources.

![Property resolution](../illustrations/properties.svg)

```mermaid
flowchart TD
  T[Theme default] --> R[Resolve effective value]
  I[Inherited value] --> R
  L[Local value or binding] --> R
  R --> E[Effective value]
  E --> D[Notify only if changed]
  D --> P[Relevant passes and subscribers]
```

Start with default/theme, inherited value, local literal or binding (mutually exclusive). Define exact precedence, absent vs explicit reset, and inheritance tree. WPF's full precedence and template system are not initial requirements. Renderer receives effective values, not bindings or theme internals. Render-only animations may override presentation state without modifying model values; define cancellation and hit-testing policy.

```rust
world.bind(label, Text::VALUE, move |cx| {
    format!("Count: {}", cx.read(counter))
});
world.bind(button, Enabled::VALUE, move |cx| {
    cx.read(document_dirty) && !cx.read(document_readonly)
});
```

Metadata that has no visual effect need not trigger rendering, but consumers (tooltip manager, accessibility, inspector) must still receive relevant notifications. Provide an inspector showing local/effective value, source, binding, subscribers and invalidation flags. Keep the public API typed; dynamic inspection can use registered erased descriptors.

# Incremental computation and scheduling

Three dependency mechanisms: structural (hierarchy), static (property/type invalidation rules), dynamic (explicit reactive graph). Do not materialise every layout, transform or inheritance edge in a graph. Use explicit graph edges for application bindings and genuinely dynamic dependencies.

![Dependencies](../illustrations/dependencies.svg)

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

![Scheduler](../illustrations/scheduler.svg)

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

# Render isolation and transactional extraction

Bevy's main/render world split and extraction schedule inspire this design. Unlike a synchronisation phase that temporarily accesses both worlds, keep render state permanently owned by the render thread. UI sends immutable incremental transactions. Renderer may use specialised SoA stores rather than ECS. Composition is another independent owner, across IPC.

![Transaction pipeline](../illustrations/transactions.svg)

```mermaid
sequenceDiagram
  participant U as UI world
  participant R as Render world
  participant C as Compositor
  U->>R: Commit epoch 41 (ordered delta)
  par UI processes next event
    U->>U: Resolve epoch 42
  and Render previous epoch
    R->>R: Apply 41, prepare and submit
    R->>C: Surface + acquire fence
  end
  R-->>U: Applied 41 / queue credit
  U->>R: Commit epoch 42
  C-->>R: Presented / release fence
```

```rust
struct SceneDelta { epoch: u64, changes: Vec<RenderOp> }
enum RenderOp {
    Create(VisualId), Destroy(VisualId),
    Reparent(VisualId, Option<VisualId>),
    SetTransform(VisualId, Affine2D),
    SetGeometry(VisualId, GeometryId),
    SetMaterial(VisualId, MaterialId),
    SetClip(VisualId, ClipId), SetOpacity(VisualId, f32),
}
```

Visual IDs are stable and separate from UI entity IDs; one widget may produce zero or many visuals. Add explicit sibling order, resource creation/release and immutable payload ownership to actual protocol. Validate whole transaction or reject without partial publication. Track base epoch and recovery snapshot; no silent dropped deltas. Distinguish applied, submitted, presented and GPU-retired epochs. Resources remain alive until all relevant GPU/compositor fences permit reuse. No shared mutable ECS; immutable ref-counted payloads are acceptable within a process.

Bound queue by bytes and transactions. Backpressure must not block input indefinitely: accumulate a pending coalesced journal or regenerate snapshot against acknowledged base; define credit/wakeup and memory limit. Coalesce consecutive property writes only when no intervening operation observes them. Preserve structural order, animation commands and lifetime operations. Record/replay transactions for debugging. Test stalled renderer and recovery.

Renderer stores rects, glyph runs, images, paths, spatial/clip trees and resource registry. Preserve painter order and clip/blend semantics during batching. Damage includes old and new bounds, filter expansion and occlusion changes; tile caching optional. Initial VideoCore backend should avoid assuming compute features; GPU service handles independent clients. Compositor may use HVS planes, direct scanout or GPU composition. Flatland-style embedding tokens and fences are inspiration, not existing Vesper API.

Animation ownership: layout-changing animation in UI; paint/transform/opacity or cached scrolling in renderer when safe; window movement/fade/workspace transitions in compositor. Model vs presentation state and hit testing must be defined. Render/compositor animation can continue while UI is blocked.

## Additional design rationale

The three relationships (component membership, ordered hierarchy, dependencies) share identity but not representation. The ECS is a database, hierarchy an index and reactivity an incremental query engine. Avoid explicit graph edges for every structural or statically known dependency. Dynamic bindings should track actual reads, including conditional branches, remove obsolete subscriptions and reject cycles. Push invalidation and pull evaluation; a diamond dependency must not observe a mixture of revisions. A single transaction should collapse multiple text/style mutations into one shaping operation.

For 100,000 entities and 200 component types, flat sparse indexes alone cost about 76 MiB. Paged indexes mitigate this but scattered rare attributes can still allocate many pages. Compare page sizes and direct storage for hot fields. A flattened preorder index provides subtree intervals, but rebuilding costs O(N); start with batched rebuilds and investigate ropes only if measured necessary. Layout remains a specialised hierarchical algorithm with memoised constraints and explicit boundaries. Dirty worklists avoid scanning unrelated entities; when most entities are dirty, dense scanning may be preferable. At 1% dirty, the initial worklist visits 1,000 rather than 100,000 entities, not a claim of 100x wall-clock speedup.

Use deterministic single-threaded UI scheduling first. Render ownership is already isolated. Later parallelise expensive shaping or independent computations. Distinguish render epochs applied, rendered, presented and GPU-retired. Never coalesce operations across observable animation, structural or resource-lifetime boundaries.

Further reading: [Salsa](https://github.com/salsa-rs/salsa), [Adapton](https://github.com/Adapton/adapton.rust), [Leptos reactive graph](https://github.com/leptos-rs/leptos/tree/main/reactive_graph), [Taffy](https://github.com/DioxusLabs/taffy). Correction to earlier ECS discussion: Fjall is a key-value storage engine, not an ECS implementation.
