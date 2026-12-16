Yes. In fact, I think ECS could be a particularly good fit for Metta's retained-mode UI framework, especially if we distinguish **ECS as a storage and processing architecture** from ECS as an application programming model.

Bevy is a very interesting reference here because it addresses both of your questions:

- Arbitrary, typed, extensible attributes attached to persistent entities.
- An independently owned render world, synchronised with the application world.

There is also a third benefit: ECS gives us a natural way to implement the pass-oriented architecture we discussed in Masonry, without requiring every widget to implement a large common interface.

## **1. What a UI entity could look like**

Instead of defining a universal `WidgetNode` containing all possible attributes, we could represent UI objects as entities with different sets of components.

**Button**

Entity 42

Parent

Children

Layout

Bounds

Interaction

Focusable

Command

Background

**Label**

Entity 43

Parent

Layout

Bounds

Text

Font

Foreground

**Scroll container**

Entity 44

Parent

Children

Layout

Bounds

ScrollOffset

Clip

Interaction

**Visual decoration**

Entity 45

Parent

Transform

Geometry

Material

Opacity

Each entity contains only the components relevant to its behaviour and appearance.

A visual decoration does not need focus handling. A layout container does not necessarily need drawable geometry. A keyboard shortcut handler might not even need bounds.

This is considerably more flexible than a conventional widget inheritance hierarchy.

```rust
let button = world.spawn((
    Button,
    Layout::default(),
    Background(Color::BLUE),
    Focusable,
    Interaction::default(),
    Command::new(SaveDocument),
));
```

The `Button` component could simply be a marker identifying entities that participate in button-specific behaviour.

There is no requirement for every entity to implement a `Widget` trait.

## **2. Bevy's dual-world rendering architecture**

Bevy does something considerably more interesting than simply running rendering systems on another thread.

It maintains two independent ECS worlds:

- **Main World:** authoritative application and simulation state.
- **Render World:** rendering-specific representation of that state.

Entities in the render world can have different components from their corresponding entities in the main world. Some entities exist exclusively in the render world.

![](../illustrations/3-1.svg)

> Only rendering-relevant information crosses the extraction boundary. GPU-specific state belongs exclusively to the render world.

Bevy explicitly synchronises entity identities and then extracts selected components and resources through its `ExtractSchedule`. Its pipelined renderer allows the next application update to overlap with rendering the previous frame.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)GitHub+2

### **Pipelined execution**

![](../illustrations/3-2.svg)

There is an important limitation: Bevy's pipelining does not eliminate synchronisation. Its render world must be returned before the next extraction can take place.

For a desktop UI, I would investigate a variation that keeps the render world permanently owned by the render thread.

## **3. Three worlds for Metta**

Given your OS architecture, we could extend Bevy's approach to three independent worlds.

### **UI World**

Application-owned

Widget behaviour

Layout constraints

Reactive properties

Focus and input

Accessibility

↓ Incremental scene transaction

### **Render World**

Renderer-owned

Visual primitives

Spatial relationships

Clip regions

GPU resources

Render batches

↓ Surface + composition transaction (IPC)

### **Composition World**

System compositor-owned

Surface handles

Window placement

Layer animations

Display assignment

Presentation fences

---

Each world has its own entity namespace, ownership rules, components and systems.

Crucially, they need not all use the same ECS implementation. The UI world might use sparse-set storage, the render world archetype storage, and the compositor a specialised graph implementation.

The protocol between them is more important than their internal representation.

## **4. ECS as an extensible property system**

This is where ECS becomes particularly elegant.

Consider WPF's attached properties. In an ECS, they are simply components.

```rust
#[derive(Component)]
struct GridPlacement {
    row: u16,
    column: u16,
    row_span: u16,
    column_span: u16,
}

#[derive(Component)]
struct Tooltip(String);

#[derive(Component)]
struct Draggable;

#[derive(Component)]
struct AutomationId(String);
```

Any entity can acquire these attributes:

```rust
world.entity_mut(button).insert((
    GridPlacement {
        row: 1,
        column: 2,
        row_span: 1,
        column_span: 1,
    },
    Tooltip("Save document".into()),
    Draggable,
));
```

The button implementation knows nothing about grids, tooltips or drag-and-drop.

Independent systems interpret those components.

```rust
fn tooltip_system(
    query: Query<(&Tooltip, &Interaction, &Bounds)>,
) {
    // Process hovered entities with tooltips.
}
```

This gives us a natural plugin architecture. A third-party library can introduce new attributes and behaviour without modifying the framework's fundamental widget types.

### **But components are not quite properties**

There is a distinction worth preserving.

| Feature              | ECS component | UI property |
| -------------------- | ------------- | ----------- |
| Typed storage        | Yes           | Yes         |
| Optional presence    | Yes           | Yes         |
| Change tracking      | Usually       | Yes         |
| Inherited values     | Custom system | Often       |
| Theme defaults       | Custom system | Often       |
| Reactive binding     | Custom system | Often       |
| Animation precedence | Custom system | Often       |
| Validation           | Custom logic  | Often       |

ECS provides the storage mechanism, but not the complete property semantics.

I would build a small property-resolution layer on top of it.

For example:

```rust
struct Property<T> {
    local: Option<T>,
    binding: Option<BindingId>,
}

struct Resolved<T>(T);
```

The renderer consumes resolved values, without needing to understand where they originated.

![](../illustrations/3-3.svg)

This combines WPF's property model with ECS's extensibility.

## **5. Systems instead of widget virtual methods**

A traditional widget engine uses dynamic dispatch:

```rust
widget.layout(context);
widget.paint(context);
widget.event(context, event);
```

An ECS architecture can express many of these operations as systems.

```rust
fn button_interaction(
    mut buttons: Query<
        (&Interaction, &mut ButtonState),
        With<Button>,
    >,
) {
    // Update button state.
}

fn button_appearance(
    mut buttons: Query<
        (&ButtonState, &mut Background),
        Changed<ButtonState>,
    >,
) {
    // Resolve visual appearance.
}
```

The benefit is that systems can operate across unrelated widget types.

A focus system does not care whether an entity is a button, text editor, slider or custom control. It only cares whether it has the appropriate focus-related components.

| System        | Relevant components                 |
| ------------- | ----------------------------------- |
| Focus         | `Focusable`, `FocusState`           |
| Scrolling     | `ScrollOffset`, `Viewport`          |
| Text shaping  | `Text`, `Font`, `ShapedText`        |
| Hit testing   | `Bounds`, `Transform`, `HitRegion`  |
| Animation     | `Animation`, target property        |
| Accessibility | `Role`, `Label`, `AccessibleState`  |
| Rendering     | `Geometry`, `Material`, `Transform` |

However, I would retain an escape hatch for complex custom widgets. A code editor's internal behaviour is not necessarily improved by decomposing every aspect of it into separate systems.

## **6. The major problem: ECS is flat, UI is hierarchical**

This is probably the biggest architectural tension.

ECS is particularly efficient at processing large numbers of entities with similar components. UI layout, clipping, event routing and inherited properties depend heavily on ordered tree traversal.

For example:

![](../illustrations/3-4.svg)

You cannot simply query all `Layout` components and calculate their sizes in arbitrary order.

Parents supply constraints to children, and children return their measured sizes. Sibling order also matters for rendering and navigation.

I would therefore make hierarchy a first-class indexed structure within the ECS.

```rust
struct Hierarchy {
    parent: Option<Entity>,
    first_child: Option<Entity>,
    last_child: Option<Entity>,
    next_sibling: Option<Entity>,
    prev_sibling: Option<Entity>,
}
```

Potentially with a separately cached traversal order.

| Operation             | Execution strategy            |
| --------------------- | ----------------------------- |
| Text shaping          | Parallel ECS query            |
| Animation sampling    | Parallel ECS query            |
| Layout                | Recursive tree traversal      |
| Transform propagation | Parent-first traversal        |
| Inherited properties  | Parent-first traversal        |
| Event bubbling        | Ancestor traversal            |
| GPU batching          | ECS query followed by sorting |
| Damage calculation    | Dirty entity traversal        |

**ECS should complement the tree, not replace it.**

## **7. Archetypes versus sparse sets**

For UI specifically, I would seriously consider a sparse-set ECS rather than a purely archetype-based one.

### **Archetype storage**

Entities with identical component sets are grouped together.

Archetype A — Button entities

| Entity | Layout | Button | Background |
| ------ | ------ | ------ | ---------- |
| 1      |        |        |            |
| 4      |        |        |            |
| 8      |        |        |            |

Archetype B — Buttons with tooltips

| Entity | Layout | Button | Background | Tooltip |
| ------ | ------ | ------ | ---------- | ------- |
| 6      |        |        |            |         |

Adding an attribute changes an entity's archetype and can require moving its table-stored components.

This works extremely well for thousands of homogeneous objects, such as particles, sprites or game characters.

But UI entities can have highly heterogeneous combinations of custom attributes.

### **Sparse-set storage**

Each component type has an independent storage.

Layout

1

2

3

4

6

8

Button

1

4

6

8

Tooltip

2

6

Focusable

1

3

4

6

8

> Adding a tooltip only modifies the tooltip component storage.

Bevy itself supports both table and sparse-set component storage. Tables favour iteration, while sparse sets favour insertion and removal.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://docs.rs\&sz=32)

Rust



My initial choice would be:

| World             | Storage                                  |
| ----------------- | ---------------------------------------- |
| UI World          | Sparse-set or hybrid ECS                 |
| Render World      | Archetype ECS or specialised SoA storage |
| Composition World | Indexed hierarchy with component storage |

The UI world benefits from extensibility. The render world benefits from homogeneous, cache-friendly processing.

This is a workload hypothesis, not a benchmark result.

## **8. Change detection is not sufficient for retained UI**

Bevy supports queries such as:

```
Query<&Text, Changed<Text>>
```

This is useful, but a desktop UI has different performance requirements from a game.

Imagine a window containing 100,000 entities, of which one changes.

Ideally, the framework should process that one entity and its affected dependencies, rather than scan the entire matching component population looking for changes.

Bevy's change detection is based on component mutation tracking; mutable access can mark a component changed even if its value remains identical.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)

GitHub



I would supplement ECS change detection with explicit dirty queues.

```rust
struct Invalidation {
    layout: DirtyQueue<Entity>,
    paint: DirtyQueue<Entity>,
    transform: DirtyQueue<Entity>,
    semantics: DirtyQueue<Entity>,
    extraction: DirtyQueue<Entity>,
}
```

When a property changes, the relevant systems are scheduled and affected entities enqueued.

For example:

```
FontSize changed
    → Text shaping invalidated
    → Layout invalidated
    → Parent layout potentially invalidated
    → Visual content invalidated
    → Render extraction required
```

The key difference from a game engine is that **the UI world should be able to go completely to sleep**.

Systems run because something changed, not because another frame has begun.

## **9. Incremental extraction rather than copying the world**

I would adapt Bevy's extraction mechanism into a journal-based protocol.


```rust
struct SceneDelta {
    epoch: u64,
    changes: Vec<SceneChange>,
}

enum SceneChange {
    Spawn(VisualId),
    Despawn(VisualId),
    SetTransform(VisualId, Transform),
    SetGeometry(VisualId, GeometryId),
    SetMaterial(VisualId, MaterialId),
    SetClip(VisualId, ClipId),
    Reparent(VisualId, Option<VisualId>),
}
```

The UI world generates a transaction from its dirty entities. The render world consumes it independently.

![](../illustrations/3-5.svg)

Advantages include no shared mutable world, no need to return ownership of the render world, independent frame scheduling, explicit resource lifetimes and a protocol that could eventually cross process boundaries.

You could also record and replay scene transactions for debugging.

The difficult part is handling backpressure. Intermediate property updates can sometimes be coalesced, but structural changes and resource lifetime operations must preserve their ordering. A bounded transaction queue and acknowledged epochs would help here.

## **10. Animation becomes particularly elegant**

Combining ECS with the Core Animation model gives us three possible animation execution locations.

| Animation                          | Execution world |
| ---------------------------------- | --------------- |
| Changing layout dimensions         | UI              |
| Changing a button's background     | Render          |
| Scrolling cached graphical content | Render          |
| Moving a window                    | Composition     |
| Window fade                        | Composition     |
| Desktop workspace transition       | Composition     |

An animation itself can be an entity.

```rust
struct Animation {
    target: VisualId,
    property: PropertyId,
    start: Instant,
    duration: Duration,
    curve: Easing,
}

struct Animate<T> {
    from: T,
    to: T,
}
```

The relevant world samples its animations independently.

A window-opening animation could continue even if the application's UI thread is blocked, because the animation belongs to the composition world.

This is where ECS and retained-mode graphics complement each other particularly well.

## **11. Which existing Rust ECS to investigate?**

| ECS                                                                    | Why investigate it                                          |
| ---------------------------------------------------------------------- | ----------------------------------------------------------- |
| [bevy_ecs](https://crates.io/crates/bevy_ecs?utm_source=chatgpt.com)   | Scheduling, change detection, relationships, hybrid storage |
| [hecs](https://github.com/Ralith/hecs?utm_source=chatgpt.com)          | Lightweight archetype-based storage                         |
| [Shipyard](https://github.com/leudz/shipyard?utm_source=chatgpt.com)   | Sparse-set architecture and component tracking              |
| [Flecs](https://github.com/SanderMertens/flecs?utm_source=chatgpt.com) | Relationships, hierarchy and expressive queries; C core     |
| [Fjall / custom sparse sets]                                           | A custom implementation could be tailored to UI workloads   |

For an initial prototype, `bevy_ecs` is attractive because it is independently usable without the Bevy game engine. Shipyard would be particularly interesting for comparing sparse-set behaviour.

For a native Vesper implementation, their platform dependencies and runtime assumptions would need investigation.

## **12. What I would actually build**

I would explore an architecture I would call a **reactive hierarchical ECS**.

It would consist of six fundamental mechanisms:

**Entity storage**

Stable generational identities and typed component stores.

**Relationship graph**

Ordered hierarchy, visual relationships and dependency edges.

**Property engine**

Inheritance, defaults, bindings and effective values.

**Invalidation engine**

Dirty queues and dependency propagation.

**System scheduler**

Dependency-ordered passes, parallel where possible.

**Extraction engine**

Incremental transactions between independently owned worlds.

The interesting consequence is that a widget no longer has to be a fundamental framework object. It can be a **bundle of components, relationships and registered behaviour**.

A button, window, vector drawing, animation, tooltip or accessibility node can all use the same underlying machinery without being forced into the same inheritance hierarchy.

I'd lean towards making ECS the internal foundation of the UI framework, but not exposing unrestricted ECS mutation as the primary application API. Typed builders, handles and reactive properties can provide a more convenient interface while preserving the framework's invariants.

The next design question I'd investigate is how to combine sparse-set component storage, hierarchical traversal and fine-grained dependency tracking into a single efficient data model. That combination, rather than a conventional game-oriented ECS alone, could become one of the defining characteristics of Metta's UI architecture.
