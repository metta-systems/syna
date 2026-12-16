# Hierarchical reactive ECS

ECS is the database, hierarchy is an index, reactivity is an incremental query engine. Component membership, hierarchy and dependencies share identity but use specialised storage.

![Storage architecture](illustrations/storage.svg)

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

![Sparse set](illustrations/sparse-set.svg)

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

![Hierarchy and preorder](illustrations/hierarchy.svg)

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
