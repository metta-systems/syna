# 02 — Existing UI frameworks: mechanisms worth borrowing

Rather than comparing these frameworks by their public APIs or widget collections, I'd examine them as architectural experiments. Each solves a different part of the retained-mode UI problem particularly well, and several have made fundamentally different choices about what exactly is retained.

For Metta, the interesting question is which of these architectural ideas deserve to become native system abstractions, and which should remain implementation details of the UI library.

## **Architectural overview**

| Framework          | Primary retained structure        | Most interesting contribution                  |
| ------------------ | --------------------------------- | ---------------------------------------------- |
| BeOS Interface Kit | Views and windows                 | Concurrent, message-oriented UI                |
| AppKit             | Views and responders              | Behaviour and command routing                  |
| Core Animation     | Layers                            | Asynchronous composition and animation         |
| Flutter            | Widgets, elements, render objects | Separation of identity, description and layout |
| WPF                | Dependency objects and visuals    | Property dependency system                     |
| Slint              | Reactive components               | Compiled reactive UI                           |
| Xilem / Masonry    | Views and persistent widgets      | Rust-native ownership and reconciliation       |
| WebRender          | Display lists and render graphs   | GPU-driven 2D rendering                        |
| Qt Quick           | Items and scene graph nodes       | UI/render thread separation                    |
| Fuchsia Flatland   | Transforms and content            | Cross-process scene composition                |

## **1. BeOS Interface Kit — concurrency as a first-class concept**

BeOS is particularly interesting because it was designed for a responsive, multithreaded desktop from the beginning, rather than having concurrency retrofitted onto an existing GUI architecture.

### **The object model**

| Class          | Responsibility                          |
| -------------- | --------------------------------------- |
| `BApplication` | Application lifecycle and messaging     |
| `BLooper`      | Message queue and dispatch thread       |
| `BHandler`     | Message recipient                       |
| `BMessenger`   | Local or remote messaging endpoint      |
| `BWindow`      | Window, message loop and view ownership |
| `BView`        | Drawing, layout and interaction         |
| `BMessage`     | Structured message container            |

The particularly elegant relationship is that `BWindow` inherits from `BLooper`, which itself inherits from `BHandler`.

A window is not merely a graphical object. It is an independently executing message-processing entity.

<figure>
![](../illustrations/2-1.svg)

Each window has its own execution context and dispatch queue.
</figure>

If one window is performing expensive work, another window can continue processing its own messages, provided they are not contending for shared resources.

### **Location-transparent messaging**

`BMessenger` is arguably the most interesting abstraction for Vesper.

A messenger represents a destination without requiring the sender to hold a pointer to the actual recipient. The destination can be inside the current process or another application.

Conceptually, a Rust equivalent could look like:

```rust
pub struct Messenger<M> {
    endpoint: Endpoint,
    _message: PhantomData<M>,
}

impl<M: Message> Messenger<M> {
    pub fn send(&self, message: M) -> Result<()>;
}
```

The application programming model becomes something resembling actors, with graphical objects owned by their respective execution contexts.

For example, a worker that finishes loading a document sends the result to the window's messenger. The window's looper dispatches the message to the owning handler, which updates the view hierarchy.

### **What I would adopt**

Window-local ownership, typed messaging and transferable messaging endpoints. However, I would separate the concept of a looper from a physical OS thread. A looper could instead be a scheduled task on an executor.

This would preserve the concurrency model without requiring hundreds of threads for hundreds of windows.

One important distinction: BeOS retains its view hierarchy, but its traditional drawing API is imperative. It is not a modern retained vector scene renderer.

**Reading:** [Haiku Book — Application Kit](https://www.haiku-os.org/docs/api/group__app.html?utm_source=chatgpt.com), [Interface Kit](https://www.haiku-os.org/docs/api/group__interface.html?utm_source=chatgpt.com).

## **2. AppKit — the responder chain**

AppKit's most interesting contribution is the separation of user intent from the object that ultimately handles it.

Traditional event systems usually ask: *Which widget received this event?*

AppKit also asks: *Which object is currently responsible for this operation?*

### **The responder chain**

`NSResponder` provides a common abstraction for views, windows, controllers and applications that can respond to events and actions.

![](../illustrations/2-2.svg)

> Illustrative responder chain. The actual chain depends on the window and controller hierarchy.

Suppose the user invokes Copy. The menu does not need to know whether the current document contains text, images, files or graphical objects.

The action travels through the appropriate responders until an object capable of performing it is found.

### **Target-action dispatch**

AppKit controls can invoke actions without directly owning application behaviour. A menu item with no explicit target can resolve its target dynamically through the responder mechanism.

This is especially powerful for:

- Undo and redo.
- Clipboard operations.
- Save and print.
- Document-specific commands.
- Menu item validation.
- Keyboard shortcuts.

A text editor, file manager and image editor can all implement Copy differently, while the system provides a consistent command vocabulary.

### **What I would adopt**

A typed command routing system independent of raw event delivery.

```
pub trait Responder {
    fn command_status(
        &self,
        command: CommandId,
    ) -> CommandStatus;

    fn execute(
        &mut self,
        command: &Command,
        cx: &mut CommandContext,
    ) -> Handled;
}
```

The system could distinguish between three hierarchies:

| Hierarchy       | Purpose                    |
| --------------- | -------------------------- |
| Visual tree     | What is displayed          |
| Widget tree     | How controls are organised |
| Responder chain | Who handles an operation   |

They frequently overlap, but they are not necessarily identical.

This would also make a system-wide menu bar possible without the shell needing knowledge of individual application widgets.

When the File menu opens, it could query `command_status` for Save, starting with the focused responder and continuing through the window and application. The menu can then enable or disable Save without knowing which document is active.

**Reading:** [Apple — NSResponder](https://developer.apple.com/documentation/appkit/nsresponder?utm_source=chatgpt.com), [Cocoa Event Handling Guide](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/EventOverview/Introduction/Introduction.html?utm_source=chatgpt.com).

## **3. Core Animation — independent visual state**

Core Animation is probably the most important reference for designing your composition layer.

Its fundamental insight is that an application should not need to redraw its interface merely because its graphical representation moves, fades, rotates or scales.

### **Three representations of a layer**

**Model tree**

![](../illustrations/2-3.svg)

> Application's intended final state

**Presentation tree**

![](../illustrations/2-4.svg)

> Currently interpolated animation state

**Render tree**

![](../illustrations/2-5.svg)

> Private rendering representation

When an application changes a layer's position, its model state can immediately contain the destination position. Meanwhile, the presentation state reflects the position currently visible during the animation.

The rendering machinery maintains its own internal representation.

This separation means animation does not have to mutate the application's logical state sixty times per second.

### **Animation example**

The model remains at its destination while the presentation state changes independently.

Suppose a layer moves from x = 0 to x = 200. When the user clicks halfway through a linear animation, the layer is visible at x = 100. Testing against the destination would miss a click near the layer's left edge.

### **Transactions**

Core Animation groups layer modifications into transactions. Instead of making each property update immediately visible, changes are committed together.

For example, resizing a layer, moving its children and changing its opacity should not expose intermediate inconsistent frames.

### **Implicit and explicit animations**

Core Animation supports both automatic animations triggered by property changes and explicitly configured animations.

For Metta, I would prefer explicit animation at the low-level protocol, with optional implicit animation policies in the toolkit.

```rust
transaction
    .set(layer, Property::Position, destination)
    .animate(layer, Property::Position, Animation {
        duration: Duration::from_millis(250),
        curve: Curve::EaseInOut,
    })
    .commit();
```

The compositor can then execute the animation even if the application is temporarily busy.

### **What I would adopt**

Retained layer properties, atomic transactions, independent presentation state and compositor-driven animations.

One complication worth addressing early is hit testing during animation. Input must use the geometry corresponding to what the user actually sees, not necessarily the final model geometry.

For Syna, I would define how the client obtains the transform at the time of the input event. The compositor could report the transform of the displayed frame, or the client could predict it from a shared animation timeline and reconcile that prediction with presentation feedback.

**Reading:** [Core Animation Programming Guide](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/Introduction/Introduction.html?utm_source=chatgpt.com).

## **4. Flutter — separate description, identity and rendering**

Flutter is frequently described as an immediate or declarative UI framework, but its underlying rendering architecture is very much retained.

It distinguishes three principal trees.

![](../illustrations/2-6.svg)

A `Widget` is an immutable configuration. An `Element` preserves the identity of a particular instance in the hierarchy. A `RenderObject` implements layout and graphical behaviour. Not every element needs a render object.

[image](https://www.google.com/s2/favicons?domain=https://docs.flutter.dev\&sz=32)Flutter

This is effectively a mechanism for compiling declarative UI descriptions into persistent objects.

### **Incremental layout**

Flutter's layout design is particularly clean because dependencies are constrained by the tree.

A parent supplies constraints; a child chooses a valid size. The parent positions the child. Relayout boundaries allow unaffected portions of the hierarchy to avoid unnecessary work.

Flutter also has a sliver protocol for viewport-oriented layout. Rather than laying out an enormous list and clipping it afterwards, a sliver receives information about the visible region and produces geometry appropriate to scrolling.

### **Repaint boundaries**

Layout boundaries and repaint boundaries solve different problems.

A scrolling or animated subtree can be isolated into a separate compositing layer, so its surrounding interface does not have to be repainted whenever it changes.

### **What I would adopt**

The constraint layout protocol, explicit invalidation boundaries, viewport-aware layout and separation of declarative descriptions from persistent identity.

I would not require Flutter-style rebuilding in the core. It could be implemented as an optional frontend over your persistent widget API.

**Reading:** [Inside Flutter](https://docs.flutter.dev/resources/inside-flutter?utm_source=chatgpt.com), [Flutter architectural overview](https://docs.flutter.dev/resources/architectural-overview?utm_source=chatgpt.com).

## **5. WPF — properties as a computational system**

WPF's most interesting innovation is not XAML. It is the dependency property system underlying it.

In a conventional framework, a property is simply a field:

```rust
struct Button {
    background: Color,
    width: f32,
}
```

In WPF, a property can have several sources, dependencies and rules governing its effective value.

### **Property resolution**

Consider a button's background colour.

| Priority | Source or adjustment | Example |
| --- | --- | --- |
| 1 | Coercion | Constrained value |
| 2 | Active animation | Interpolated colour |
| 3 | Local value or binding | Application override |
| 4 | Template and style | Button appearance |
| 5 | Inherited value | Parent context |
| 6 | Default metadata | Fallback value |

> Simplified WPF property precedence, highest priority first.

Validation determines whether a proposed value is acceptable. The framework resolves the effective value from the applicable sources and can coerce it to satisfy constraints.

[image](https://www.google.com/s2/favicons?domain=https://learn.microsoft.com\&sz=32)Microsoft Learn+1

This enables an application to override a theme property without destroying the theme itself. Removing the override restores the underlying value.

![Property sources feed resolution, which notifies observers only when the effective value changes](../illustrations/properties.svg)

### **Property metadata**

Properties can also describe their effects on the framework.

A Rust-inspired equivalent might be:

```rust
pub const FONT_SIZE: Property<f32> =
    Property::new("font-size", 14.0)
        .inheritable()
        .affects(Dirty::LAYOUT | Dirty::PAINT);

pub const BACKGROUND: Property<Color> =
    Property::new("background", Color::TRANSPARENT)
        .affects(Dirty::PAINT);

pub const OPACITY: Property<f32> =
    Property::new("opacity", 1.0)
        .affects(Dirty::COMPOSITE);
```

The property system automatically knows which framework operations must run when a value changes.

### **Attached properties**

Another particularly useful WPF concept is that a container can define properties applicable to its children.

For example, `Grid.Row` belongs conceptually to the grid, but is set on a child.

```
grid.add(button)
    .set(Grid::ROW, 2)
    .set(Grid::COLUMN, 1);
```

The button itself does not need to understand grid layout.

This resembles an ECS component system: arbitrary typed data can be associated with an object without changing its type.

### **Control templates**

WPF separates a control's behaviour from its graphical representation. A button can be visually reconstructed using a template while preserving its interaction, command handling and accessibility behaviour.

This is considerably more powerful than simply changing colours and fonts.

### **What I would adopt**

Typed property identifiers, automatic invalidation, opt-in inheritance, attached layout properties and replaceable control templates.

I would avoid reproducing WPF's entire precedence system. It is powerful but difficult to reason about. A property inspector showing where each effective value originated would be essential.

**Reading:** [Dependency properties overview](https://learn.microsoft.com/en-us/dotnet/desktop/wpf/properties/dependency-properties-overview?utm_source=chatgpt.com), [WPF graphics rendering overview](https://learn.microsoft.com/en-us/dotnet/desktop/wpf/graphics-multimedia/wpf-graphics-rendering-overview?utm_source=chatgpt.com).

## **6. Slint — fine-grained reactive UI**

Slint takes a different approach from Flutter.

Instead of repeatedly generating UI descriptions and comparing them, it expresses relationships between properties.

```
export component Counter inherits Window {
    in-out property <int> count: 0;

    VerticalLayout {
        Text {
            text: "Count: " + root.count;
        }

        Button {
            text: "Increment";
            clicked => {
                root.count += 1;
            }
        }
    }
}
```

The text property depends on `count`. Changing `count` invalidates that binding.

### **Dependency graph**

![](../illustrations/2-7.svg)

This is closer to a spreadsheet's computational model than React's component model.

A binding can be marked dirty when one of its dependencies changes and evaluated when its value is subsequently needed.

### **Why compilation matters**

Slint's declarative language allows its compiler to analyse UI definitions ahead of time. Component structure, types and some property relationships can be resolved before execution.

That makes it attractive for embedded environments where memory allocation and runtime overhead matter.

### **Reactivity versus reconciliation**

|                      | Slint-style bindings                | Flutter-style rebuilding    |
| -------------------- | ----------------------------------- | --------------------------- |
| Update granularity   | Individual properties               | Widget subtrees             |
| Persistent structure | Component instances                 | Elements and render objects |
| Structural changes   | Conditional and repeated components | Reconciliation              |
| Main complexity      | Dependency tracking                 | Identity matching           |
| Static interfaces    | Particularly attractive             | Also supported              |

### **What I would adopt**

A fine-grained reactive property engine, preferably usable directly from Rust without requiring a separate language.

```
let count = Signal::new(0);

label.bind(Text::VALUE, move || {
    format!("Count: {}", count.get())
});
```

I would investigate lazy evaluation, dependency tracking, batching and cycle detection before introducing a UI DSL.

Each time a binding runs, record the properties it reads and drop dependencies it no longer uses. This lets a conditional binding follow the active branch. If evaluation encounters a cycle, show the chain of property names in the inspector.

The main disadvantage is that reactive graphs can become difficult to debug. The framework should expose the graph and explain why a particular binding was reevaluated.

**Reading:** [Slint language documentation](https://docs.slint.dev/latest/docs/slint/?utm_source=chatgpt.com), [Slint implementation](https://github.com/slint-ui/slint?utm_source=chatgpt.com).

## **7. Xilem and Masonry — designing for Rust rather than against it**

Of all the widget frameworks here, Masonry is probably the closest to what I would want as the foundation of Metta's UI library.

It separates the retained widget engine from the application programming model.

![](../illustrations/2-8.svg)

> Masonry provides the mechanism; higher-level frameworks provide the programming model.

### **Masonry: the retained foundation**

Masonry deliberately avoids embedding reconciliation or reactive dataflow into its widget engine.

Its interesting design elements include controlled widget mutation through `WidgetMut`, a tree arena for widget storage, typed properties, and a centrally managed sequence of processing passes.

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)GitHub

The controlled mutation model is especially important in Rust.

Rather than letting arbitrary application code hold mutable references to widgets indefinitely, the framework can provide temporary access through an API that also maintains invalidation metadata.

Conceptually:

```rust
ui.edit_widget(label_id, |mut label| {
    label.set_text("Updated");
});
```

### **Xilem: statically typed reconciliation**

Xilem creates lightweight Rust view descriptions and uses them to update retained objects. It takes advantage of Rust's type system to specialise the reconciliation logic rather than representing everything through a universal dynamically typed virtual DOM.

Its architecture supports memoisation and type erasure where needed.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://github.com\&sz=32)GitHub

A simplified version of the underlying idea:

```rust
trait View<State> {
    type Element;
    type ViewState;

    fn build(&self) -> (Self::Element, Self::ViewState);

    fn rebuild(
        &self,
        previous: &Self,
        element: &mut Self::Element,
        state: &mut Self::ViewState,
    );
}
```

This allows a statically typed view hierarchy to know precisely what kind of retained object it creates and updates.

### **Pass-oriented architecture**

Masonry also provides a good reference for organising framework internals as explicit passes rather than scattered callbacks.

```
Mutation
    ↓
Event processing
    ↓
State update
    ↓
Layout
    ↓
Composition
    ↓
Painting
    ↓
Accessibility
```

This is quite similar to a compiler pipeline. Each pass has a defined responsibility and operates on retained state.

### **What I would adopt**

Almost the entire architectural philosophy: a deliberately unopinionated retained engine, explicit ownership, controlled mutation, typed properties and independently implementable frontends.

I would also adopt Masonry's emphasis on headless testing and introspection. GUI correctness should be testable without running the OS compositor or even having a GPU.

**Reading:** [Masonry architecture](https://github.com/linebender/xilem/blob/main/masonry/ARCHITECTURE.md?utm_source=chatgpt.com), [Xilem architecture](https://github.com/linebender/xilem/blob/main/xilem/ARCHITECTURE.md?utm_source=chatgpt.com), [Tree arena implementation](https://github.com/linebender/xilem/tree/main/tree_arena?utm_source=chatgpt.com).

## **8. WebRender — treating UI rendering like a game engine**

WebRender, originally developed as part of Servo and subsequently integrated into Firefox, is particularly interesting because it approaches 2D rendering as a GPU workload rather than as a sequence of traditional drawing operations.

It is also written primarily in Rust.

### **Scene building versus frame building**

WebRender distinguishes between constructing a graphical scene and producing a particular frame from that scene.

![](../illustrations/2-9.svg)

This distinction allows scrolling and certain animations to produce new frames without rebuilding the entire scene. Scene construction, frame construction and GPU execution can also overlap.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://wiki.mozilla.org\&sz=32)MozillaWiki

### **Separate spatial, picture and clip trees**

This is one of WebRender's most interesting internal decisions.

![](../illustrations/2-10.svg)

Rather than attaching every transform and clipping operation directly to a drawable object, WebRender maintains independent structures that describe these relationships.

[image](https://www.google.com/s2/favicons?domain=https://source.firefox.dev\&sz=32)Firefox Source Docs documentation

This allows multiple graphical primitives to share coordinate systems and clipping information.

For example, scrolling a document could require updating a single spatial node rather than individually moving thousands of text and image primitives.

### **Picture caching**

WebRender can cache portions of rendered content in tiles.

![](../illustrations/2-11.svg)

> Green - Cached tile
> Orange - Invalidated tile

Only invalidated regions need to be regenerated. The remaining tiles can be reused.

### **Render task graph**

Effects introduce dependencies between rendering operations. A blurred shadow, for example, requires intermediate rendering passes.

![](../illustrations/2-12.svg)

Instead of executing effects recursively as drawing calls, the renderer can construct a dependency graph, schedule work and manage temporary render targets.

### **What I would adopt**

Independent spatial nodes, retained display lists, picture caching, render task graphs and GPU batching.

When building batches, preserve painter's order wherever overlapping primitives depend on it. Grouping translucent shapes by material can change the blended colour if it reverses their drawing order.

I would start by tracking damaged regions. Before adding a tile cache, benchmark scrolling and local edits on VideoCore to see whether the saved rasterisation work outweighs the memory and bandwidth costs.

For VideoCore hardware, I would pay particular attention to memory bandwidth, tile sizes, texture formats and unnecessary offscreen rendering. WebRender's architecture is useful even if you implement a much smaller renderer.

**Reading:**

- [Firefox rendering architecture](https://source.firefox.dev/docs/gfx/RenderingOverview.html?utm_source=chatgpt.com)
- [WebRender picture caching](https://mozillagfx.wordpress.com/2018/11/02/webrender-picture-caching/?utm_source=chatgpt.com)
- [WebRender batching](https://mozillagfx.wordpress.com/2018/11/21/webrender-batching/?utm_source=chatgpt.com)
- [WebRender culling](https://mozillagfx.wordpress.com/2018/11/08/webrender-culling/?utm_source=chatgpt.com)

## **9. Qt Quick — independent rendering threads**

Qt Quick is architecturally very different from traditional Qt Widgets.

Its graphical objects are represented by `QQuickItem`, while the renderer operates on a separate hierarchy of `QSGNode` objects.

| Class              | Responsibility     |
| ------------------ | ------------------ |
| `QQuickItem`       | Logical UI item    |
| `QSGNode`          | Scene graph node   |
| `QSGGeometryNode`  | Drawable geometry  |
| `QSGTransformNode` | Transformation     |
| `QSGOpacityNode`   | Opacity            |
| `QSGClipNode`      | Clipping           |
| `QSGMaterial`      | Rendering material |

### **Synchronisation boundary**

Qt Quick's threaded render loop is particularly interesting because it establishes a controlled synchronisation phase between application state and rendering state.

![](../illustrations/2-13.svg)

> Simplified Qt Quick threaded rendering lifecycle.

During synchronisation, the GUI thread is temporarily blocked while the render thread updates its scene representation. Afterwards, the GUI can continue handling events while rendering proceeds.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://doc.qt.io\&sz=32)Qt 6.12.0

This avoids arbitrary concurrent mutation of scene objects.

### **Retained geometry**

Qt Quick can retain geometry and material state across frames. Changing a transformation does not necessarily require regenerating vertex data.

Its renderer can also combine compatible geometry into batches, reducing the number of GPU draw calls.

### **An alternative for Rust**

Instead of blocking the UI thread during scene synchronisation, Metta could use immutable scene snapshots or incremental transactions.

```rust
struct SceneTransaction {
    epoch: u64,
    changes: Vec<SceneChange>,
}

enum SceneChange {
    Create(NodeId, Node),
    Remove(NodeId),
    Reparent(NodeId, NodeId),
    Transform(NodeId, Affine2D),
    Geometry(NodeId, GeometryId),
    Material(NodeId, MaterialId),
}
```

The render worker would exclusively own its rendering representation. The UI thread would communicate changes rather than directly modifying that representation.

This trades synchronisation stalls for transaction storage and resource lifetime management.

For Syna, I would bound the number of outstanding transactions and have the render worker acknowledge processed epochs. When the queue fills, the UI thread can defer the next submission. Keep resources alive until the last GPU work that references them has completed.

### **What I would adopt**

Independent render ownership, retained GPU geometry, material abstractions and a well-defined synchronisation boundary.

I would experiment with transaction-based synchronisation before adopting Qt's blocking approach.

**Reading:** [Qt Quick Scene Graph](https://doc.qt.io/qt-6/qtquick-visualcanvas-scenegraph.html?utm_source=chatgpt.com), [Scene Graph Renderer](https://doc.qt.io/qt-6/qtquick-visualcanvas-scenegraph-renderer.html?utm_source=chatgpt.com).

## **10. Fuchsia Flatland — distributed scene graphs**

Flatland is probably the single most relevant existing composition protocol for Vesper.

It is not a widget toolkit or a vector graphics renderer. It is a retained-mode system composition API for combining content produced by independent processes.

### **Transforms and content**

Flatland separates two fundamental object types.

| Object    | Responsibility                                          |
| --------- | ------------------------------------------------------- |
| Transform | Hierarchy, positioning, clipping and related attributes |
| Content   | Images, solid fills or embedded views                   |

A transform can have children and attached content. Its descendants inherit the relevant spatial attributes.

The important part is that the global composition graph can be assembled from independently authored graphs belonging to different processes.

[image](https://www.google.com/s2/favicons?domain=https://fuchsia.dev\&sz=32)Fuchsia+1

![](../illustrations/2-14.svg)

The shell controls where the application appears. The application controls its own graphical content.

Neither needs direct access to the other's scene objects.

### **Cross-process embedding**

Flatland establishes parent-child connections using paired creation tokens. One endpoint belongs to the embedding viewport, the other to the embedded view.

This maps extremely well onto a capability-based operating system.

An illustrative Vesper API might be:

```rust
let (host, guest) = ViewLink::create();

desktop.attach(window_transform, host);

// Transfer capability to application.
application.send(guest);
```

The application receives authority to provide content for a particular view, not authority to manipulate the desktop.

This would enable out-of-process widgets, application previews, embedded terminals, video players and independently implemented desktop components.

### **Transactional presentation**

Flatland queues modifications and applies them through `Present()`.

The protocol also includes presentation scheduling, synchronisation fences, presentation credits and feedback about when submitted content became visible.&#x20;

[image](https://www.google.com/s2/favicons?domain=https://fuchsia.dev\&sz=32)Fuchsia

![](../illustrations/2-15.svg)

Presentation credits are particularly elegant. A client cannot submit unlimited frames and overwhelm the compositor. The compositor explicitly communicates submission capacity.

This is a form of backpressure built into the graphics protocol.

An acquire fence tells the compositor when the producer has finished writing a buffer. A release fence tells the producer when it can reuse that buffer. A client can have credit to submit another frame while the compositor is still reading the previous buffer.

### **Direct display composition**

Flatland can potentially hand compatible layers directly to the display controller rather than compositing everything through the GPU.

This is especially interesting for your Raspberry Pi target, where the HVS could handle compatible scaling, positioning and blending operations.

The compositor could choose between:

- Direct scanout for fullscreen applications.
- HVS composition for compatible layers.
- GPU composition for complex effects.
- A mixture of hardware and GPU-composited layers.

### **What I would adopt**

Distributed composition graphs, paired embedding capabilities, transactional presentation, explicit fences, presentation credits and hardware-aware composition.

I would keep vector rendering outside this protocol. The compositor should understand surfaces and layers, not buttons, glyph shaping or arbitrary widget behaviour.

**Reading:** [Flatland architecture](https://fuchsia.dev/fuchsia-src/concepts/ui/scenic/flatland?utm_source=chatgpt.com), [Flatland timeline](https://fuchsia.dev/fuchsia-src/concepts/ui/scenic/flatland/timeline?utm_source=chatgpt.com), [Flatland protocol definition](https://fuchsia.googlesource.com/fuchsia/+/refs/heads/main/sdk/fidl/fuchsia.ui.composition/flatland.fidl?utm_source=chatgpt.com).

## **11. How I would combine these ideas for Metta**

These frameworks are not necessarily competing approaches. Most of their best ideas operate at different levels of abstraction.

![](../illustrations/2-16.svg)

### **The most valuable individual ideas**

| Concept                            | Borrow from               | Priority          |
| ---------------------------------- | ------------------------- | ----------------- |
| Capability-backed view embedding   | Flatland                  | Essential         |
| Atomic scene transactions          | Flatland / Core Animation | Essential         |
| Persistent widget ownership        | Masonry                   | Essential         |
| Constraint-based layout            | Flutter                   | Essential         |
| Controlled mutation                | Masonry                   | Essential         |
| Independent coordinate systems     | WebRender                 | Essential         |
| Typed command routing              | AppKit                    | High              |
| Message-oriented windows           | BeOS                      | High              |
| Property metadata and invalidation | WPF                       | High              |
| Render thread isolation            | Qt Quick                  | High              |
| Independent animation state        | Core Animation            | High              |
| Fine-grained reactivity            | Slint                     | Later             |
| Typed reconciliation               | Xilem                     | Optional frontend |
| Tiled picture caching              | WebRender                 | Optimisation      |

## **12. What I would read first**

In order of relevance to the actual implementation, rather than historical importance:

| Order | Material                     | Design question it answers                                     |
| ----- | ---------------------------- | -------------------------------------------------------------- |
| 1     | Flatland protocol            | How do independent processes compose graphical content?        |
| 2     | Masonry architecture         | How do we implement retained UI objects idiomatically in Rust? |
| 3     | WebRender rendering overview | How do we represent graphical scenes efficiently?              |
| 4     | Core Animation guide         | How do we decouple application state from presentation?        |
| 5     | Inside Flutter               | How do we implement incremental layout?                        |
| 6     | BeOS Application Kit         | How should graphical applications execute and communicate?     |
| 7     | WPF property system          | How do we implement styling and automatic invalidation?        |
| 8     | AppKit responder chain       | How do we route user intent?                                   |
| 9     | Qt Quick renderer            | How do we synchronise rendering and UI execution?              |
| 10    | Slint / Xilem internals      | How should application developers describe interfaces?         |

## **13. One particularly important architectural distinction**

I would establish three independently usable retained-mode APIs in Metta.

| API                 | Consumer                                        |
| ------------------- | ----------------------------------------------- |
| Widget API          | Desktop applications                            |
| Graphical scene API | Editors, custom controls, visualisation tools   |
| Composition API     | Applications, games, shell, other UI frameworks |

A text editor might use all three. A game might use only the composition API and the 3D graphics API. An alternative GUI toolkit might use the graphical scene API while implementing its own widgets.

**The native widget toolkit should be a consumer of the OS graphics architecture, not the architecture itself.**

That is the common lesson I take from studying these systems together, and it fits your earlier intention to allow independently rendering applications to present through Surface handles without giving the compositor exclusive control over GPU rendering.

The Rust examples above sketch proposed Metta interfaces. The recommendations are architectural hypotheses that still need benchmarking and validation against Vesper. The reading links are starting points for further study and have not been independently verified here.
