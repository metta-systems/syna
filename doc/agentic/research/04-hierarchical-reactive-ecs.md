# 04 — Hierarchical reactive ECS and render isolation

I think we can arrive at something considerably simpler than a general-purpose ECS combined with a general-purpose reactive runtime.

The important observation is that a retained UI has **three distinct kinds of relationships between its objects**, each requiring a different access pattern:

- **Component membership:** which entities have a particular attribute or capability?
- **Hierarchy:** which entities belong to which parents, and in what order?
- **Dependencies:** which computations become invalid when a particular value changes?

Trying to represent all three using the same storage mechanism would probably be a mistake. Instead, I would give them a common identity system and specialised storage structures.

Let's call this architecture a **Hierarchical Reactive ECS (HRECS)** for now.

## **1. The fundamental data model**

![](../illustrations/4-1.svg)

The world becomes a collection of cooperating indexes over the same entities.

```rust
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

For example, a button can acquire a tooltip and drag behaviour after creation.

```rust
let button = world.spawn((
    Button, Layout::default(), Focusable,
    Interaction::default(), Command::new(SaveDocument),
));
world.entity_mut(button).insert((Tooltip("Save document".into()), Draggable));
```

The tooltip and drag systems each interpret their own components. A complex control such as a code editor can still manage its internal behaviour directly and expose only the capabilities that other systems need.

## **2. Entity identity**

I would use a compact 64-bit generational entity identifier.

```rust
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
#[repr(transparent)]
pub struct Entity(NonZeroU64);
```

![](../illustrations/4-2.svg)

This allows an `Option<Entity>` to occupy eight bytes while supporting efficient lookup into index-based structures.

Reserve generation zero so even index zero has a nonzero handle. Check the full 32-bit generation and slot occupancy on every lookup. Retire a slot before its generation wraps to prevent an old handle from becoming valid again.

The entity registry could contain relatively little information:

```rust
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

```rust
struct SparseSet<T> {
    sparse: Vec<u32>,
    entities: Vec<Entity>,
    values: Vec<T>,
}
```

The sparse array maps an entity index to a position in the dense arrays.

Use a sentinel for an absent entry. For a populated slot, compare the dense entity with the full handle before returning its value. On swap-removal, clear the removed entity's slot and repair the sparse index of any entity moved into the gap. Keep handles across structural edits and reacquire component references afterwards.

![Sparse lookup from entity index to dense value](../illustrations/sparse-set.svg)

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

![](../illustrations/4-3.svg)

```rust
struct PagedSparseSet<T> {
    sparse: PagedArray<u32>,
    entities: Vec<Entity>,
    values: Vec<T>,
}
```

I would benchmark page sizes of 256, 512 and 1024 entries.

Include both clustered and scattered attributes. A rare component can still allocate a page for every instance if the indices are widely spaced. Compare archetype storage for homogeneous render objects as a separate workload.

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

```rust
struct HierarchyNode {
    parent: Option<Entity>,
    first_child: Option<Entity>,
    last_child: Option<Entity>,
    prev_sibling: Option<Entity>,
    next_sibling: Option<Entity>,
}
```

![](../illustrations/4-4.svg)

This gives constant-time structural splicing when the relevant entities are already known, excluding cycle validation and secondary index maintenance.

Attach, detach, reparent and reorder must preserve sibling order, reciprocal links and a single parent per child in each forest. Walk the proposed parent's ancestors in O(depth) to reject cycles before changing any links.

On reparenting, invalidate both old and new layout paths. Revisit inherited values, transforms, clips, hit regions and extracted visuals for the moved subtree wherever their inputs changed.

However, linked structures have poor cache locality during large traversals.

### **The solution: two representations**

Maintain a mutable hierarchy and a derived, flattened traversal index.

**Mutable hierarchy**

![](../illustrations/4-5.svg)

**Flattened preorder index**

![](../illustrations/4-6.svg)

```rust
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

In the diagram, B occupies positions `[1, 4)`, covering B, C and D. Reverse preorder visits descendants before parents but reverses sibling order. Use an explicit postorder traversal when sibling order matters.

This allows us to perform:

- Parent-first processing using preorder.
- Descendant-first processing using reverse preorder.
- Constant-time subtree range lookup.
- Efficient subtree skipping.
- Linear scans for transforms, visibility and inherited properties.

For the first implementation, I would rebuild this index once after a batch of structural changes.

Mark the index stale on the first edit and rebuild it in O(N) before the next range lookup. Measure component access separately. Contiguous entity IDs in the traversal array can still point to scattered component data.

Later, if profiling shows structural edits are expensive, we can investigate chunked preorder sequences, ropes or order-maintenance data structures.

Do not start with dynamic Euler-tour trees or link-cut trees. They solve more general problems than a typical UI hierarchy requires.

## **5. Multiple hierarchies**

There is another reason to keep hierarchy independent of component storage: a UI has more than one meaningful tree.

**Logical hierarchy**

![](../illustrations/4-7.svg)

> Ownership and events

**Visual hierarchy**

![](../illustrations/4-8.svg)

> Drawing and transforms

**Layout hierarchy**

![](../illustrations/4-9.svg)

> Constraints and sizing

**Semantic hierarchy**

![](../illustrations/4-10.svg)

> Accessibility

A tooltip, for example, might logically belong to a button but visually belong to a window-wide overlay.

We could support typed hierarchy kinds:

```rust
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

For the prototype, I would give the logical tree ownership of its children. Destroying a logical parent recursively destroys its owned descendants. Removing a node from a non-owning tree only detaches its links there. Removing a tooltip overlay, for instance, must leave the button alive.

## **6. The dependency graph**

This is where the architecture starts to become more interesting than a conventional ECS.

ECS tracks changes to components. But it does not inherently know that changing a font size affects text shaping, layout, geometry and accessibility.

We need dependencies between individual values and computations.

### **What should a dependency refer to?**

Not simply an entity. That is too coarse.

Not necessarily a component either. A component might contain multiple independently changing values.

I would introduce a typed property identity and an addressable property instance.

```rust
pub struct PropertyId(u32);

pub struct PropertyKey {
    entity: Entity,
    property: PropertyId,
}
```

A property key identifies a particular value on a particular entity.

```rust
PropertyKey {
    entity: button,
    property: BACKGROUND.id(),
}
```

A computation can depend on multiple property instances.

![](../illustrations/4-11.svg)

A change to `FontSize` should invalidate the text shaping computation, not blindly mark the entire entity as changed.

### **Graph representation**

```rust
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
    Signal(SignalId),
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

```rust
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

```rust
pub struct Property<C, T> {
    id: PropertyId,
    read: fn(&C) -> &T,
    write: fn(&mut C, T),
    invalidates: DirtyFlags,
}
```

For example:

```rust
pub const FONT_SIZE: Property<TextStyle, f32> =
    Property::new(
        |style| &style.size,
        |style, value| style.size = value,
        Dirty::TEXT | Dirty::MEASURE | Dirty::PAINT,
    );
```

The actual implementation could generate these descriptors using a derive macro.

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
```

This avoids allocating an individual ECS component for every single property while preserving fine-grained change tracking.

Application code could then use:

```rust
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

### **Resolving effective values**

Register descriptors at runtime with type information, defaults, inheritance rules, validation, equality and invalidation flags. Use stable schema identifiers for persistence and IPC. Runtime property IDs are local to the process.

![Property resolution and change notification](../illustrations/properties.svg)

For the first prototype, I would give a local literal or binding highest priority. Setting either replaces the other. An absent local value inherits from the logical parent if the descriptor allows it, then falls back to the theme or descriptor default. An explicit reset selects that default directly. Clearing the reset restores normal inheritance.

Compare effective values before notifying subscribers. Define how each descriptor compares floating-point values, including NaNs, and how it identifies resource revisions. The renderer receives only the resolved value.

Adding or removing a component changes which properties are available. Invalidate readers of those properties, including readers that previously found no value. A whole-component edit needs a tracked guard that compares fields on exit or conservatively invalidates every field.

An inspector can use type-erased descriptors to show the local and effective values, their source, the binding, subscribers and dirty flags. Application code keeps its typed accessors.

## **9. Reactive bindings**

For dynamic dependencies, I would use automatic dependency discovery.

```rust
world.bind(label, Text::VALUE, move |cx| {
    format!("Count: {}", cx.read(counter))
});
```

During evaluation, `cx.read()` records the dependency.

```rust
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

False

![](../illustrations/4-12.svg)

True

![](../illustrations/4-13.svg)

> Only the currently selected branch is subscribed to. Changing the inactive text does not invalidate this binding.

When the binding reevaluates, its dependency edges are updated to match the new reads.

Collect reads separately and replace both sides of the subscription links only after evaluation succeeds. Bindings must be pure. When a source disappears, unlink its edges in both directions and invalidate its readers. I would let optional reads return `None` and report a binding error for a missing required source.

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

Before committing, demand the values needed for layout, visible content and accessibility. Compare each result with the previous output so unchanged results can stop further work.

For example, updating the text, font and font size in one transaction should cause one text shaping operation, not three.

### **Glitch-free evaluation**

Consider a diamond dependency:

![](../illustrations/4-14.svg)

If A changes, D must not observe a new B combined with an old C.

The runtime should resolve dirty upstream dependencies before evaluating a downstream computation. Transaction boundaries prevent intermediate inconsistent values from becoming visible.

I would also detect reactive cycles explicitly and reject them, rather than introduce arbitrary fixed-point iteration into the property engine.

Mark each computation as evaluating while it is on the evaluation stack. Re-entering an active computation identifies a cycle. Report the path through the stack and discard the incomplete result.

## **10. Incremental invalidation**

We now have enough machinery to implement efficient invalidation.

The key is to separate **detecting a change** from **processing a change**.

```rust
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
    style: DirtyQueue,
    text: DirtyQueue,
    measure: DirtyQueue,
    arrange: DirtyQueue,
    transform: DirtyQueue,
    clip: DirtyQueue,
    paint: DirtyQueue,
    hit_test: DirtyQueue,
    semantics: DirtyQueue,
    extract: DirtyQueue,
}
```

The flags themselves provide queue deduplication.

```
fn invalidate(&mut self, entity: Entity, flags: Dirty) {
    if !self.entities.contains(entity) {
        return;
    }
    let current = &mut self.dirty[entity.index()];
    let newly_dirty = flags & !*current;

    *current |= flags;

    self.queues.enqueue(entity, newly_dirty);
}
```

The important property is that repeatedly invalidating the same entity does not repeatedly enqueue it.

Check the generation again on dequeue because a slot may have been reused. Clear the current pass's queued bit **before** processing the entity. A second invalidation during processing can then enqueue it again.

| Change | Work to schedule |
| --- | --- |
| Font size | Resolve style, shape text and measure. Arrange, repaint, update hit regions and extract as needed. |
| Background | Resolve style, paint and extract the changed material. |
| Translation | Propagate transforms, update hit regions and extract. |
| Tooltip text | Notify the tooltip manager, inspector and any accessibility readers. Paint only if visible. |
| Opacity | Extract the new value. Update hit regions and semantics if their policies depend on opacity. |

Later passes can still be skipped if their input values remain unchanged.

The distinction between invalidated and actually changed is important. A new text value may produce the same measured size. In that case, parent layout need not change.

## **11. Hierarchical invalidation**

Some changes propagate upwards. Others propagate downwards.

**Upward**

![](../illustrations/4-15.svg)

> Intrinsic size changes propagate towards ancestors.

**Downward**

![](../illustrations/4-16.svg)

> Transforms and inherited properties propagate towards descendants.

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

A parent may measure the same child under several constraints in one pass. Check both the constraints and relevant input revisions on each request. A single reverse preorder scan cannot express those requests.

This is similar to memoised recursive computation.

### **Layout boundaries**

Consider a window with three major regions.

![](../illustrations/4-17.svg)

> Editing a line of text should not require measuring the toolbar and sidebar again.

A layout boundary isolates a subtree whose internal size changes cannot affect its ancestors, for example because its external dimensions are constrained.

A fixed-size viewport is a particularly useful boundary.

Check whether an ancestor also consumes a baseline or intrinsic size before stopping propagation. For long lists, instantiate and measure only the rows needed around the visible viewport.

I would make boundaries an explicit part of the layout protocol, not an incidental optimisation.

## **13. The scheduler**

A game ECS generally runs a schedule every frame. Our ECS should run a schedule only when work exists.

The processing pipeline might look like this:

![](../illustrations/4-18.svg)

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

Skip passes with empty worklists. If a later pass dirties an earlier one, revisit the affected passes before publishing the transaction. Bound retries and report the systems involved if the work fails to converge. Once animations and pending work finish, sleep until input, a timer, presentation feedback or a mutation wakes the scheduler.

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

Only resolved graphical changes are journalled. One widget may produce no visuals or several. Give each visual a stable `VisualId` independent of the UI entity that produced it.

```rust
struct SceneDelta {
    base_epoch: u64,
    epoch: u64,
    changes: Vec<RenderOp>,
}

enum RenderOp {
    Create(VisualId),
    Destroy(VisualId),
    Reparent(VisualId, Option<VisualId>),
    SetTransform(VisualId, Affine2D),
    SetGeometry(VisualId, GeometryId),
    SetMaterial(VisualId, MaterialId),
    SetClip(VisualId, ClipId),
    SetOpacity(VisualId, f32),
}
```

![](../illustrations/4-19.svg)

This is where our architecture differs most significantly from Bevy.

The render world never needs access to the UI world. It receives a sequence of committed state changes.

The render thread owns its world permanently. Validate each immutable delta against the last applied epoch, including references and ordering, before publishing any part of it. If the base differs or validation fails, keep the previous scene and request a recovery snapshot. The full protocol also needs sibling ordering, resource creation and release, and explicit ownership of payloads. Within one process, immutable payloads can be reference counted.

A tooltip metadata update generates no render operation unless it changes something visible. A colour change generates a material update. A layout change might generate several transform and geometry updates.

The render world can use a completely different storage architecture.

For example, its drawable objects could be grouped into specialised dense arrays:

```rust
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

Preserve painter's order, clipping and blending when batching draws. Damage includes the old and new bounds, areas reached by filters and regions exposed by changes in occlusion. Measure the benefit of tile caching separately.

### **Transaction coalescing**

If the UI produces three consecutive updates:

```rust
SetOpacity(node, 0.3)
SetOpacity(node, 0.6)
SetOpacity(node, 0.9)
```

They can potentially be reduced to the last update, provided no intervening operation depends on the earlier values.

Structural changes, animation commands and resource lifetimes need stronger ordering guarantees.

Treat these operations as barriers to coalescing. Bound the queue by both bytes and transaction count. When credits run out, keep processing input and accumulate a bounded pending journal. If it fills, flag the scene for a fresh snapshot once outstanding epochs are acknowledged. Preserve observable commands that a snapshot cannot reproduce.

### **Presentation and resource lifetime**

The renderer should also distinguish between an epoch being applied, rendered, presented and retired by the GPU. These are different events with different resource lifetime implications.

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
  C-->>R: Presentation feedback
  C-->>R: Release fence signals safe reuse by the client
```

An applied epoch returns queue credit and wakes the producer. GPU submission schedules the work. The acquire fence signals when the compositor may read the surface, and presentation feedback identifies what reached the display. Reuse resources only after all relevant GPU work has retired and the compositor has released its references.

The GPU service should support independent clients. For the first VideoCore backend, avoid requiring compute shaders. Across IPC, the compositor can choose HVS planes, direct scanout or GPU composition. Flatland's paired embedding tokens and fences are design references for a proposed Vesper protocol.

### **Animation ownership**

Keep layout animation in the UI world. The renderer can animate paint, transforms, opacity and cached scrolling when layout is unaffected. The compositor owns window motion, fades and workspace transitions. Both can keep animating while the UI thread is busy.

Keep the target value in the model and sample the presentation value independently. For a moving control, hit test against the displayed transform at the event time. On cancellation, I would return the sampled value to the owner so a replacement animation can start from the visible position.

## **15. Expected scaling behaviour**

The goal is for processing cost to depend primarily on the affected part of the UI rather than the total size of the world.

Let:

- $N$ = total entities.
- $K$ = changed visuals.
- $V_a$ = affected dependency nodes.
- $D$ = hierarchy depth.
- $S$ = affected subtree size.
- $E_a$ = affected dependency edges.

| Operation                                   | Target complexity         |
| ------------------------------------------- | ------------------------- |
| Read property, excluding evaluation         | O(1)                      |
| Write property, excluding propagation       | Amortised O(1)            |
| Enqueue invalidation                        | Amortised O(1)            |
| Upward invalidation                         | O(D)                      |
| Mark dirty subtree                          | Amortised O(1)            |
| Process dirty subtree                       | O(S)                      |
| Reactive invalidation, excluding evaluation | $O(V_a + E_a)$            |
| Extract changed visuals                     | O(K + emitted operations) |
| Rebuild traversal index                     | O(N)                      |
| Idle UI processing                          | No scheduled work         |

A full traversal is still perfectly appropriate when most entities are dirty. We could dynamically switch between dirty worklists and dense scans when the affected population exceeds some threshold.

At 1% dirty in a world of 100,000 entities, the worklist starts with 1,000 visits. Propagation and the cost of each visit determine the actual speedup. Benchmark the crossover point with representative workloads.

## **16. Existing implementations worth investigating**

I would not try to find one library that implements this entire architecture. Instead, investigate libraries specialising in its individual mechanisms.

| Project                                                                               | What to investigate                               |
| ------------------------------------------------------------------------------------- | ------------------------------------------------- |
| [hecs](https://github.com/Ralith/hecs)                                                | Archetype storage for homogeneous render objects  |
| [Shipyard](https://github.com/leudz/shipyard)                                         | Sparse-set ECS and component tracking             |
| [Bevy ECS](https://github.com/bevyengine/bevy/tree/main/crates/bevy_ecs)              | System scheduling, relationships, change tracking |
| [Flecs](https://github.com/SanderMertens/flecs)                                       | Hierarchical queries and relationships            |
| [Masonry tree arena](https://github.com/linebender/xilem/tree/main/tree_arena)        | Tree-oriented ownership and mutation              |
| [Salsa](https://github.com/salsa-rs/salsa)                                            | Revision-based incremental computation            |
| [Adapton](https://github.com/Adapton/adapton.rust)                                    | Demand-driven incremental computation             |
| [Leptos reactive graph](https://github.com/leptos-rs/leptos/tree/main/reactive_graph) | Dynamic reactive dependency tracking              |
| [Taffy](https://github.com/DioxusLabs/taffy)                                          | Layout algorithms and caching                     |
| [Slint](https://github.com/slint-ui/slint)                                            | Property bindings and dependency tracking         |

A correction to the [earlier ECS discussion](03-orig.md) concerns Fjall. It is a key-value storage engine and falls outside the ECS comparison.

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

Record and replay transactions with the renderer deliberately stalled. Check that input remains responsive, memory stays bounded and the recovered scene matches uninterrupted playback. Include a rejected delta to exercise snapshot recovery.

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
