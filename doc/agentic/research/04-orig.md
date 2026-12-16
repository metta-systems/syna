I think we can arrive at something considerably simpler than a general-purpose ECS combined with a general-purpose reactive runtime.

The important observation is that a retained UI has **three distinct kinds of relationships between its objects**, each requiring a different access pattern:

- **Component membership:** which entities have a particular attribute or capability?
- **Hierarchy:** which entities belong to which parents, and in what order?
- **Dependencies:** which computations become invalid when a particular value changes?

Trying to represent all three using the same storage mechanism would probably be a mistake. Instead, I would give them a common identity system and specialised storage structures.

Let's call this architecture a **Hierarchical Reactive ECS (HRECS)** for now.

## **1. The fundamental data model**

The world becomes a collection of cooperating indexes over the same entities.

```
pub struct World {
    entities: EntityRegistry,
    components: ComponentRegistry,
    hierarchy: HierarchyStore,
    dependencies: DependencyGraph,
    invalidation: InvalidationQueues,
    journal: ChangeJournal,
}
```

The entity registry owns identity and lifetime. Everything else describes some aspect of an entity.

Importantly, none of these structures needs to know about buttons, sliders, windows or other specific widgets.

## **2. Entity identity**

I would use a compact 64-bit generational entity identifier.

```
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Entity(NonZeroU64);
```

This allows an `Option<Entity>` to occupy eight bytes while supporting efficient lookup into index-based structures.

The entity registry could contain relatively little information:

```
struct EntitySlot {
    generation: u32,
    flags: EntityFlags,
    components: ComponentMask,
}
```

A component mask allows us to quickly determine which components an entity possesses and which stores need updating when it is destroyed.

For extensibility, I would consider a small inline mask with overflow storage rather than impose a fixed limit on registered component types.

Entities should be world-local. A UI entity identifier should never automatically be interpreted as a render-world entity identifier or a Vesper capability.

## **3. Sparse-set component storage**

The basic storage structure is straightforward:

```
struct SparseSet<T> {
    sparse: Vec<u32>,
    entities: Vec<Entity>,
    values: Vec<T>,
}
```

The sparse array maps an entity index to a position in the dense arrays.

### **Interactive sparse-set example**

Select an entity to see how its component is located.

Entity 2Entity 7Entity 4Entity 9

`sparse[{selected}] = {dense}` → `values[{dense}]` = Blue

The main advantage is that inserting a custom attribute does not move any unrelated component data.

| Operation              | Complexity                                    |
| ---------------------- | --------------------------------------------- |
| Get component          | O(1)                                          |
| Check membership       | O(1)                                          |
| Insert component       | Amortised O(1)                                |
| Remove component       | O(1), swap-remove                             |
| Iterate component type | O(number of components)                       |
| Query multiple types   | Scan smallest suitable store and probe others |

### **Paged sparse arrays**

There is one important optimisation for UI workloads.

Suppose we have 100,000 entities and 200 registered component types. Allocating a full 32-bit sparse index for every type would consume approximately 76 MiB just for the sparse indexes.

That is unacceptable on smaller Raspberry Pi systems.

Instead, use paged sparse arrays:

```
struct PagedSparseSet<T> {
    sparse: PagedArray<u32>,
    entities: Vec<Entity>,
    values: Vec<T>,
}
```

I would benchmark page sizes of 256, 512 and 1024 entries.

Frequently present components could instead use direct entity-indexed storage. Marker components could use bitsets.

This gives us a hybrid storage policy without requiring archetypes.

| Component       | Suggested storage            |
| --------------- | ---------------------------- |
| Hierarchy       | Direct indexed               |
| Dirty flags     | Direct indexed               |
| Layout state    | Direct indexed or sparse set |
| Text            | Sparse set                   |
| Tooltip         | Paged sparse set             |
| Focusable       | Bitset                       |
| Custom metadata | Paged sparse set             |
| Animation       | Sparse set                   |

## **4. Hierarchy as a specialised ECS index**

A conventional ECS would represent hierarchy using `Parent` and `Children` components.

I would go slightly further and make ordered hierarchy a native operation of the world.

The reason is that hierarchy is not just data. It has structural invariants, traversal semantics and invalidation consequences.

```
struct HierarchyNode {
    parent: Option<Entity>,
    first_child: Option<Entity>,
    last_child: Option<Entity>,
    prev_sibling: Option<Entity>,
    next_sibling: Option<Entity>,
}
```

This gives constant-time structural splicing when the relevant entities are already known, excluding cycle validation and secondary index maintenance.

However, linked structures have poor cache locality during large traversals.

### **The solution: two representations**

Maintain a mutable hierarchy and a derived, flattened traversal index.

**Mutable hierarchy**

**Flattened preorder index**

```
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

Now an entire subtree occupies a contiguous interval.

This allows us to perform:

- Parent-first processing using preorder.
- Descendant-first processing using reverse preorder.
- Constant-time subtree range lookup.
- Efficient subtree skipping.
- Linear scans for transforms, visibility and inherited properties.

For the first implementation, I would rebuild this index once after a batch of structural changes.

Later, if profiling shows structural edits are expensive, we can investigate chunked preorder sequences, ropes or order-maintenance data structures.

Do not start with dynamic Euler-tour trees or link-cut trees. They solve more general problems than a typical UI hierarchy requires.

## **5. Multiple hierarchies**

There is another reason to keep hierarchy independent of component storage: a UI has more than one meaningful tree.

**Logical hierarchy**

Ownership and events

**Visual hierarchy**

Drawing and transforms

**Layout hierarchy**

Constraints and sizing

**Semantic hierarchy**

Accessibility

A tooltip, for example, might logically belong to a button but visually belong to a window-wide overlay.

We could support typed hierarchy kinds:

```
pub struct Logical;
pub struct Visual;
pub struct Layout;
pub struct Semantic;

pub struct Hierarchy<K> {
    nodes: PagedArray<HierarchyNode>,
    traversal: TraversalIndex,
    kind: PhantomData<K>,
}
```

I would not allocate four independent hierarchies for every entity by default. Initially, the logical tree could also serve as the layout tree, with separate relationships introduced only where they diverge.

## **6. The dependency graph**

This is where the architecture starts to become more interesting than a conventional ECS.

ECS tracks changes to components. But it does not inherently know that changing a font size affects text shaping, layout, geometry and accessibility.

We need dependencies between individual values and computations.

### **What should a dependency refer to?**

Not simply an entity. That is too coarse.

Not necessarily a component either. A component might contain multiple independently changing values.

I would introduce a typed property identity and an addressable property instance.

```
pub struct PropertyId(u32);

pub struct PropertyKey {
    entity: Entity,
    property: PropertyId,
}
```

A property key identifies a particular value on a particular entity.

```
PropertyKey {
    entity: button,
    property: BACKGROUND.id(),
}
```

A computation can depend on multiple property instances.

A change to `FontSize` should invalidate the text shaping computation, not blindly mark the entire entity as changed.

### **Graph representation**

```
struct DependencyGraph {
    nodes: Arena<DependencyNode>,
    edges: Arena<DependencyEdge>,
}

struct DependencyNode {
    kind: NodeKind,
    revision: u64,
    state: EvaluationState,
    inputs: EdgeList,
    subscribers: EdgeList,
}

enum NodeKind {
    Source(PropertyKey),
    Computation(ComputationId),
}
```

Both directions are important:

- Inputs allow us to validate and reevaluate a computation.
- Subscribers allow us to propagate invalidation.

I would use compact edge handles and small inline adjacency lists where possible, rather than a separate heap allocation for every edge.

## **7. Do not put everything into the dependency graph**

This is a critical design decision.

Imagine 100,000 UI entities, each with 20 properties and several derived values. Representing every possible dependency as an explicit graph edge would become unnecessarily expensive.

Many UI dependencies are already known structurally.

For example:

| Dependency                                   | Best representation       |
| -------------------------------------------- | ------------------------- |
| Child layout depends on parent constraints   | Hierarchy                 |
| Global transform depends on parent transform | Hierarchy                 |
| Font size inherited from parent              | Hierarchy                 |
| Text shaping depends on font and text        | Static invalidation rules |
| Label depends on application counter         | Dynamic dependency graph  |
| Button enabled depends on document state     | Dynamic dependency graph  |
| Render geometry depends on computed bounds   | Static invalidation rules |

I would implement **three dependency mechanisms**, not one.

**Structural dependencies**

Implicit relationships encoded by the hierarchy. No additional graph edges required.

**Static dependencies**

Registered invalidation rules associated with component and property types.

**Dynamic dependencies**

Explicit graph edges created by reactive bindings and application computations.

This is probably the most important optimisation in the whole design. The dynamic dependency graph should be sparse not only in its storage, but also in what we choose to represent in it.

## **8. Properties and components**

I would make a clear distinction between components, properties and signals.

```
struct TextStyle {
    font: FontId,
    size: f32,
    weight: FontWeight,
    color: Color,
}
```

`TextStyle` is a component.

`FONT_SIZE` is a typed property that accesses part of that component.

A signal is an independently observable value that might not belong to an entity at all.

```
pub struct Property<C, T> {
    id: PropertyId,
    read: fn(&C) -> &T,
    write: fn(&mut C, T),
    invalidates: DirtyFlags,
}
```

For example:

```
pub const FONT_SIZE: Property<TextStyle, f32> =
    Property::new(
        |style| &style.size,
        |style, value| style.size = value,
        Dirty::TEXT | Dirty::LAYOUT | Dirty::PAINT,
    );
```

The actual implementation could generate these descriptors using a derive macro.

```
#[derive(Component, Properties)]
struct TextStyle {
    #[property(inherit, affects(TEXT, LAYOUT, PAINT))]
    size: f32,

    #[property(inherit, affects(PAINT))]
    color: Color,

    #[property(inherit, affects(TEXT, LAYOUT, PAINT))]
    weight: FontWeight,
}
```

This avoids allocating an individual ECS component for every single property while preserving fine-grained change tracking.

Application code could then use:

```
world.set(label, TextStyle::SIZE, 18.0);
world.set(label, TextStyle::COLOR, Color::WHITE);
```

Only the relevant property dependencies and processing passes are invalidated.

### **Component granularity**

| Approach                             | Advantage                          | Disadvantage                    |
| ------------------------------------ | ---------------------------------- | ------------------------------- |
| Every property is a component        | Maximum flexibility                | Many stores and lookups         |
| Large components                     | Efficient access to related fields | Coarse invalidation             |
| Components with property descriptors | Locality and fine-grained tracking | More sophisticated mutation API |

I would choose the third approach.

## **9. Reactive bindings**

For dynamic dependencies, I would use automatic dependency discovery.

```
world.bind(label, Text::VALUE, move |cx| {
    format!("Count: {}", cx.read(counter))
});
```

During evaluation, `cx.read()` records the dependency.

```
world.bind(button, Enabled::VALUE, move |cx| {
    cx.read(document_dirty) &&
    !cx.read(document_readonly)
});
```

The graph is constructed automatically from actual reads.

This becomes particularly useful for conditional dependencies:

```
world.bind(label, Text::VALUE, move |cx| {
    if cx.read(show_details) {
        cx.read(detailed_text)
    } else {
        cx.read(summary_text)
    }
});
```

**Show details**

FalseTrue

Only the currently selected branch is subscribed to. Changing the inactive text does not invalidate this binding.

When the binding reevaluates, its dependency edges are updated to match the new reads.

### **Push versus pull evaluation**

There are three possible models.

| Model  | Behaviour                               |
| ------ | --------------------------------------- |
| Push   | Immediately recompute downstream values |
| Pull   | Recompute when a value is requested     |
| Hybrid | Push invalidation, pull computation     |

I would use the hybrid model.

A property mutation marks its subscribers potentially stale. Computations are evaluated when a processing pass or another binding actually needs their values.

This allows multiple updates to collapse into a single evaluation.

For example, updating the text, font and font size in one transaction should cause one text shaping operation, not three.

### **Glitch-free evaluation**

Consider a diamond dependency:

If A changes, D must not observe a new B combined with an old C.

The runtime should resolve dirty upstream dependencies before evaluating a downstream computation. Transaction boundaries prevent intermediate inconsistent values from becoming visible.

I would also detect reactive cycles explicitly and reject them, rather than introduce arbitrary fixed-point iteration into the property engine.

## **10. Incremental invalidation**

We now have enough machinery to implement efficient invalidation.

The key is to separate **detecting a change** from **processing a change**.

```
bitflags! {
    struct Dirty: u16 {
        const STYLE      = 1 << 0;
        const TEXT       = 1 << 1;
        const MEASURE    = 1 << 2;
        const ARRANGE    = 1 << 3;
        const TRANSFORM  = 1 << 4;
        const CLIP       = 1 << 5;
        const PAINT      = 1 << 6;
        const HIT_TEST   = 1 << 7;
        const SEMANTICS  = 1 << 8;
        const EXTRACT    = 1 << 9;
    }
}
```

Each entity has dirty flags. Each processing pass has a work queue.

```
struct DirtyQueue {
    entities: Vec<Entity>,
}

struct InvalidationQueues {
    text: DirtyQueue,
    measure: DirtyQueue,
    arrange: DirtyQueue,
    transform: DirtyQueue,
    paint: DirtyQueue,
    extract: DirtyQueue,
}
```

The flags themselves provide queue deduplication.

```
fn invalidate(&mut self, entity: Entity, flags: Dirty) {
    let current = &mut self.dirty[entity.index()];
    let newly_dirty = flags & !*current;

    *current |= flags;

    self.queues.enqueue(entity, newly_dirty);
}
```

The important property is that repeatedly invalidating the same entity does not repeatedly enqueue it.

### **Interactive invalidation example**

Select a property to see which stages require work.

Changed property

Font size

Background colour

Label text

Visual translation

Tooltip metadata

Layer opacity

Style resolution

Skipped

Text shaping

Skipped

Measure

Skipped

Arrange

Skipped

Transform

Skipped

Paint

Skipped

Hit testing

Skipped

Accessibility

Skipped

Render extraction

Scheduled

Illustrative invalidation rules. Later passes can still be skipped if their input values remain unchanged.

The distinction between invalidated and actually changed is important. A new text value may produce the same measured size. In that case, parent layout need not change.

## **11. Hierarchical invalidation**

Some changes propagate upwards. Others propagate downwards.

**Upward**

Intrinsic size changes propagate towards ancestors.

**Downward**

Transforms and inherited properties propagate towards descendants.

### **Upward propagation**

Layout invalidation walks towards the root until it reaches a layout boundary or an ancestor already marked dirty.

The eventual layout computation can stop propagating changes if the measured size remains unchanged.

### **Downward propagation**

For inherited properties and transforms, the flattened hierarchy gives us a contiguous subtree interval.

But we should not necessarily mark every descendant immediately.

Instead, record the dirty subtree root:

```
struct DirtySubtree {
    root: Entity,
    flags: Dirty,
}
```

When the corresponding processing pass runs, it traverses that subtree. Overlapping dirty subtrees can be merged.

This makes invalidating a large subtree cheap, even if subsequently processing it requires visiting many descendants.

For inherited properties, traversal can stop at an overriding value, provided no other dependency crosses that boundary.

## **12. Incremental layout**

Layout is probably the least suitable operation for conventional ECS queries.

I would implement it as a specialised hierarchical algorithm that reads and writes ECS components.

```
struct LayoutCache {
    constraints: Constraints,
    measured_size: Size,
    bounds: Rect,
    revision: u64,
}
```

The layout engine can reuse a previous result when the constraints are identical and all relevant inputs remain valid.

```
fn measure(
    cx: &mut LayoutContext,
    entity: Entity,
    constraints: Constraints,
) -> Size {
    if let Some(size) = cx.cached_measure(entity, constraints) {
        return size;
    }

    let size = cx.measure_node(entity, constraints);
    cx.cache_measure(entity, constraints, size);

    size
}
```

A parent layout algorithm can call `measure()` on its children without knowing whether they need to be recomputed.

This is similar to memoised recursive computation.

### **Layout boundaries**

Consider a window with three major regions.

Editing a line of text should not require measuring the toolbar and sidebar again.

A layout boundary isolates a subtree whose internal size changes cannot affect its ancestors, for example because its external dimensions are constrained.

A fixed-size viewport is a particularly useful boundary.

I would make boundaries an explicit part of the layout protocol, not an incidental optimisation.

## **13. The scheduler**

A game ECS generally runs a schedule every frame. Our ECS should run a schedule only when work exists.

The processing pipeline might look like this:

Systems declare their dependencies and access requirements.

```
scheduler.add_system(
    shape_text
        .reads::<Text>()
        .reads::<TextStyle>()
        .writes::<ShapedText>()
        .triggered_by(Dirty::TEXT)
        .before(LayoutPass),
);
```

I would support three kinds of systems:

| System kind  | Trigger                                      |
| ------------ | -------------------------------------------- |
| Reactive     | Specific dirty entities                      |
| Event-driven | Messages or input events                     |
| Continuous   | Active animations or explicit frame requests |

A reactive system receives a worklist rather than scanning the entire world.

```
fn shape_text(
    dirty: Worklist<TextDirty>,
    query: Query<(&Text, &TextStyle, &mut ShapedText)>,
) {
    for entity in dirty {
        // Process this entity.
    }
}
```

Independent systems can run in parallel when their component accesses do not conflict.

However, I would initially implement a deterministic, single-threaded UI scheduler. Rendering already happens independently, and parallelising small UI passes may cost more than it saves.

Text shaping and expensive custom computations are good candidates for later parallelisation.

## **14. Connecting it to the render world**

The dependency graph, hierarchy and ECS now give us a natural extraction mechanism.

Only resolved graphical changes are journalled.

```
enum RenderOp {
    Create(VisualId),
    Destroy(VisualId),
    Reparent(VisualId, Option<VisualId>),
    SetTransform(VisualId, Affine2D),
    SetGeometry(VisualId, GeometryId),
    SetMaterial(VisualId, MaterialId),
    SetOpacity(VisualId, f32),
}
```

This is where our architecture differs most significantly from Bevy.

The render world never needs access to the UI world. It receives a sequence of committed state changes.

A tooltip metadata update generates no render operation unless it changes something visible. A colour change generates a material update. A layout change might generate several transform and geometry updates.

The render world can use a completely different storage architecture.

For example, its drawable objects could be grouped into specialised dense arrays:

```
struct RenderWorld {
    rectangles: RectStore,
    glyph_runs: GlyphRunStore,
    images: ImageStore,
    paths: PathStore,
    spatial: SpatialTree,
    clips: ClipTree,
    resources: ResourceRegistry,
}
```

There is no requirement that it use a generic ECS at all.

### **Transaction coalescing**

If the UI produces three consecutive updates:

```
SetOpacity(node, 0.3)
SetOpacity(node, 0.6)
SetOpacity(node, 0.9)
```

They can potentially be reduced to the last update, provided no intervening operation depends on the earlier values.

Structural changes, animation commands and resource lifetimes need stronger ordering guarantees.

The renderer should also distinguish between an epoch being applied, rendered, presented and retired by the GPU. These are different events with different resource lifetime implications.

## **15. Expected scaling behaviour**

The goal is for processing cost to depend primarily on the affected part of the UI rather than the total size of the world.

Let:

- \\(N\\) = total entities.
- \\(K\\) = affected entities.
- \\(D\\) = hierarchy depth.
- \\(S\\) = affected subtree size.
- \\(E_a\\) = affected dependency edges.

| Operation                             | Target complexity         |
| ------------------------------------- | ------------------------- |
| Read property                         | O(1)                      |
| Write property, excluding propagation | Amortised O(1)            |
| Enqueue invalidation                  | Amortised O(1)            |
| Upward invalidation                   | O(D)                      |
| Mark dirty subtree                    | Amortised O(1)            |
| Process dirty subtree                 | O(S)                      |
| Reactive invalidation                 | O(\\(E_a\\))              |
| Extract changed visuals               | O(K + emitted operations) |
| Rebuild traversal index               | O(N)                      |
| Idle UI processing                    | No scheduled work         |

The following illustrates the difference between scanning all entities and processing an explicit dirty worklist.

Total entities

1,00010,000100,000

Dirty entities

**1%**

Entities visited by the initial change-processing pass

Full scan

100,000

Dirty worklist

1,000

# **100×**

Fewer initial entity visits. This is a theoretical operation-count comparison, not a measured performance improvement. Dependency propagation and layout may expand the affected set.

A full traversal is still perfectly appropriate when most entities are dirty. We could dynamically switch between dirty worklists and dense scans when the affected population exceeds some threshold.

## **16. Existing implementations worth investigating**

I would not try to find one library that implements this entire architecture. Instead, investigate libraries specialising in its individual mechanisms.

| Project                                                                                                      | What to investigate                               |
| ------------------------------------------------------------------------------------------------------------ | ------------------------------------------------- |
| [Shipyard](https://github.com/leudz/shipyard?utm_source=chatgpt.com)                                         | Sparse-set ECS and component tracking             |
| [Bevy ECS](https://github.com/bevyengine/bevy/tree/main/crates/bevy_ecs?utm_source=chatgpt.com)              | System scheduling, relationships, change tracking |
| [Flecs](https://github.com/SanderMertens/flecs?utm_source=chatgpt.com)                                       | Hierarchical queries and relationships            |
| [Masonry tree arena](https://github.com/linebender/xilem/tree/main/tree_arena?utm_source=chatgpt.com)        | Tree-oriented ownership and mutation              |
| [Salsa](https://github.com/salsa-rs/salsa?utm_source=chatgpt.com)                                            | Revision-based incremental computation            |
| [Adapton](https://github.com/Adapton/adapton.rust?utm_source=chatgpt.com)                                    | Demand-driven incremental computation             |
| [Leptos reactive graph](https://github.com/leptos-rs/leptos/tree/main/reactive_graph?utm_source=chatgpt.com) | Dynamic reactive dependency tracking              |
| [Taffy](https://github.com/DioxusLabs/taffy?utm_source=chatgpt.com)                                          | Layout algorithms and caching                     |
| [Slint](https://github.com/slint-ui/slint?utm_source=chatgpt.com)                                            | Property bindings and dependency tracking         |

Salsa and Adapton are particularly interesting additions to our earlier research. They approach incremental computation as a fundamental problem rather than something specific to graphical interfaces.

## **17. Suggested implementation structure**

I would consider making the hierarchical reactive ECS a standalone library, independent of the UI framework itself.

```
world/
├── entity.rs
├── registry.rs
├── storage/
│   ├── sparse_set.rs
│   ├── paged_array.rs
│   ├── dense.rs
│   └── bitset.rs
├── hierarchy/
│   ├── forest.rs
│   └── traversal.rs
├── property/
│   ├── descriptor.rs
│   ├── registry.rs
│   └── resolution.rs
├── reactive/
│   ├── graph.rs
│   ├── signal.rs
│   └── binding.rs
├── invalidation/
│   ├── dirty.rs
│   └── worklist.rs
├── schedule/
│   ├── system.rs
│   └── scheduler.rs
└── transaction.rs
```

The actual UI library would consume it:

```
ui-core
    └── hierarchical-reactive-ecs

ui-layout
    └── ui-core

ui-widgets
    └── ui-core + ui-layout

ui-scene
    └── extraction protocol

ui-render
    └── ui-scene + graphics API
```

This could potentially be useful beyond UI: document editors, desktop shell state, scene management and even incremental compiler infrastructure.

## **18. What I would prototype first**

## **01**

**Entity and component storage**

Generational handles, paged sparse sets, typed queries and controlled mutation.

## **02**

**Ordered hierarchy**

Attach, detach, reparent, traversal indexes and subtree intervals.

## **03**

**Property descriptors**

Typed field access, change detection and static invalidation rules.

## **04**

**Incremental processing**

Dirty queues, layout caching and hierarchical invalidation.

## **05**

**Reactive graph**

Signals, dynamic bindings, revision tracking and cycle detection.

## **06**

**Render extraction**

Independent render world and bounded transactional synchronisation.

For benchmarking, I would use representative UI workloads rather than game ECS benchmarks: large static trees, a single changing label, inherited theme changes, virtualised lists, repeated subtree reparenting, and a deliberately stalled render thread.

The important measurements are memory per entity, mutation cost, number of visited entities, dependency graph size, transaction size and latency from input to presentation.

## **19. Architectural decisions I would make now**

| Decision             | Proposed design                         |
| -------------------- | --------------------------------------- |
| Entity identity      | 64-bit generational handles             |
| Component storage    | Hybrid, sparse-set first                |
| Hierarchy            | Native ordered forests                  |
| Traversal            | Cached flattened preorder               |
| Property granularity | Typed descriptors over component fields |
| Dependency tracking  | Structural + static + dynamic           |
| Reactive evaluation  | Push invalidation, pull evaluation      |
| Change processing    | Explicit dirty worklists                |
| Layout               | Cached hierarchical algorithm           |
| Scheduling           | Event-driven, deterministic initially   |
| Render isolation     | Incremental immutable transactions      |
| Idle behaviour       | No continuous update loop               |

These are proposed design choices rather than benchmark-validated conclusions. In particular, sparse-set locality, hierarchy index rebuilding, dependency graph memory overhead and transaction backpressure need experimental validation.

The most interesting outcome of this design is that **ECS becomes the database, hierarchy becomes an index, and reactivity becomes an incremental query engine.**

That is a much stronger foundation for a retained-mode UI framework than simply adapting a game ECS and adding widgets to it.
