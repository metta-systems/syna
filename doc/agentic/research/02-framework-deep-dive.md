# 02 — Existing UI frameworks: mechanisms worth borrowing

Detailed reconstruction from the conversation summary, not verbatim. Links are reading pointers, not newly verified citations. The objective is to borrow mechanisms rather than adopt a whole toolkit.

## 1. BeOS / Haiku — ownership and messaging

BApplication and BWindow participate in the BLooper/BHandler messaging model. BMessage carries data and BMessenger addresses handlers, including across application boundaries. BView represents the interface hierarchy. Window-local loopers provide natural ownership boundaries: UI mutations execute on the owning looper rather than sharing a globally mutable tree. Adopt window-local ownership and typed transferable messengers; a looper could be an executor task rather than a dedicated OS thread. Traditional imperative drawing is not the desired retained graphical core.

```mermaid
flowchart LR
 A[Application] --> M[Messenger]
 M --> L[Window looper]
 L --> H[Handler or view]
```

[Application Kit](https://www.haiku-os.org/docs/api/group__app.html) · [Interface Kit](https://www.haiku-os.org/docs/api/group__interface.html)

## 2. AppKit — responder chain and commands

Separate command routing from pointer dispatch and visual hierarchy. Target-action decouples controls from command implementations; the responder chain can find an appropriate handler based on focus and context. This is especially valuable for system menus, keyboard shortcuts and document commands. A menu item should ask whether Save is available rather than hard-code which widget owns the operation.

```rust
trait Responder {
    fn command_status(&self, command: CommandId) -> CommandStatus;
    fn execute(&mut self, command: CommandId) -> Handled;
}
```

```mermaid
flowchart LR
 M[Menu or shortcut] --> F[Focused responder]
 F --> W[Window responder]
 W --> A[Application responder]
```

[NSResponder](https://developer.apple.com/documentation/appkit/nsresponder) · [Event overview](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/EventOverview/Introduction/Introduction.html)

## 3. Core Animation — model, presentation and render trees

Model state describes target values; presentation state represents current animated values; render state is the rendering implementation's representation. Transactions commit changes together. Animations can continue independently of the application thread. Adopt explicit low-level animations with optional implicit toolkit transitions. Hit testing of moving elements must account for presentation state, not just target coordinates; define a feedback or prediction protocol.

```mermaid
flowchart LR
 M[Model target] --> T[Atomic transaction]
 T --> R[Render state]
 R --> P[Presentation state]
 P -. feedback .-> M
```

[Core Animation guide](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/Introduction/Introduction.html)

## 4. Flutter — persistent identity and constraint layout

Widgets are immutable descriptions, elements maintain persistent identity and lifecycle, render objects implement layout and painting. This separates declarative frontend reconstruction from retained engine state. Constraints go down, sizes go up, parents position children. Relayout and repaint boundaries limit invalidation. Slivers make viewport-aware layout and virtualisation fundamental rather than an afterthought. Adopt constraint layout and boundaries; keep declarative reconciliation optional.

```mermaid
flowchart TD
 W[Widget description] --> E[Persistent element]
 E --> R[Render object]
 P[Parent] -->|constraints| C[Child]
 C -->|size| P
```

[Inside Flutter](https://docs.flutter.dev/resources/inside-flutter) · [Architecture](https://docs.flutter.dev/resources/architectural-overview)

## 5. WPF — extensible properties and templates

Dependency properties support effective values, metadata, inheritance, bindings, animation and validation. Precedence includes coercion, animation, local values, template/style values, inheritance and defaults (simplified, not the complete WPF ordering). Attached properties let a container add layout information without modifying a child's class. Replaceable control templates separate behaviour from appearance. Adopt typed descriptors, metadata-driven invalidation and an inspector that explains effective values. Avoid reproducing the entire precedence system initially.

```rust
let font_size = Property::new("font-size", 14.0)
    .inheritable().affects(Dirty::LAYOUT | Dirty::PAINT);
grid.add(button).set(Grid::ROW, 2);
```

![Property resolution](../illustrations/properties.svg)

[Dependency properties](https://learn.microsoft.com/en-us/dotnet/desktop/wpf/properties/dependency-properties-overview) · [Graphics rendering overview](https://learn.microsoft.com/en-us/dotnet/desktop/wpf/graphics-multimedia/wpf-graphics-rendering-overview)

## 6. Slint — fine-grained bindings

Property bindings track dependencies and can evaluate lazily after invalidation. A compiled DSL can make UI descriptions efficient and inspectable. Adopt dynamic dependency discovery, batched updates, cycle diagnostics and property inspection, but do not require a DSL for the core.

```rust
let counter = Signal::new(0);
label.bind(Text::VALUE, move || format!("{}", counter.get()));
```

[Slint documentation](https://docs.slint.dev/latest/docs/slint/) · [Source](https://github.com/slint-ui/slint)

## 7. Xilem / Masonry — retained engine and optional reconciliation

Masonry provides a retained widget engine, controlled WidgetMut access, tree arena and explicit processing passes. This enables headless testing and avoids arbitrary mutation that bypasses invalidation. Xilem provides a typed declarative frontend with build/rebuild and retained view state. Keep the engine independent of the frontend; typed reconciliation is optional.

```rust
ui.edit_widget(label_id, |mut label| label.set_text("Updated"));
trait View<State> {
    type Element;
    type ViewState;
    // build and rebuild retain element identity and view state.
}
```

[Masonry architecture](https://github.com/linebender/xilem/blob/main/masonry/ARCHITECTURE.md) · [Xilem architecture](https://github.com/linebender/xilem/blob/main/xilem/ARCHITECTURE.md) · [Tree arena](https://github.com/linebender/xilem/tree/main/tree_arena)

## 8. WebRender — graphical scene and frame construction

Distinguish scene building from frame building. Spatial nodes share transforms; clip and picture structures encode clipping and grouping. Picture/tile caching avoids rerasterising unchanged content. Render task graphs describe intermediate rendering work, while GPU batching reduces submission overhead. Preserve painter ordering and blending constraints when batching. This matters particularly on VideoCore, where bandwidth and intermediate render targets can dominate costs. Adopt independent spatial structures, damage tracking and later tile caching; benchmark rather than assume a win.

```mermaid
flowchart TD
 S[Scene] --> P[Spatial and clip structures]
 S --> C[Pictures and primitives]
 P --> F[Frame builder]
 C --> F
 F --> T[Render task graph]
 T --> B[GPU batches]
```

[Firefox rendering overview](https://source.firefox.dev/docs/gfx/RenderingOverview.html) · [Mozilla graphics engineering blog](https://mozillagfx.wordpress.com/)

## 9. Qt Quick — render-thread isolation

QQuickItem and QSGNode separate application items from render nodes. In the threaded render loop, synchronisation happens while the GUI thread is blocked, then rendering proceeds independently. The attractive property is renderer ownership of scene state, not the blocking synchronisation itself. For Syna, investigate immutable snapshots or incremental transactions, with explicit resource lifetime and backpressure.

```rust
struct SceneTransaction {
    epoch: u64,
    changes: Vec<SceneChange>,
}
// Create, Remove, Transform, Geometry, Material, Reparent
```

[Qt Quick scene graph](https://doc.qt.io/qt-6/qtquick-visualcanvas-scenegraph.html) · [Renderer](https://doc.qt.io/qt-6/qtquick-visualcanvas-scenegraph-renderer.html)

## 10. Fuchsia Flatland — distributed composition

Flatland separates transforms and content, supports cross-process embedding through paired tokens, and commits updates with Present. Fences coordinate buffer readiness and release; present credits enforce backpressure; presentation feedback informs clients. Map the embedding concept to capability pairs rather than global window IDs. The compositor owns desktop composition, not vector or widget rendering. Consider hybrid GPU composition, HVS planes and direct scanout where supported.

```rust
let (host, guest) = ViewLink::create();
desktop.attach(window_transform, host);
application.send(guest);
```

```mermaid
sequenceDiagram
 participant A as Application
 participant C as Compositor
 A->>C: Link and surface transaction
 A->>C: Present with readiness fence
 C-->>A: Credits and presentation feedback
 C-->>A: Release fence
```

[Flatland](https://fuchsia.dev/fuchsia-src/concepts/ui/scenic/flatland) · [Timeline](https://fuchsia.dev/fuchsia-src/concepts/ui/scenic/flatland/timeline) · [Protocol](https://fuchsia.googlesource.com/fuchsia/+/refs/heads/main/sdk/fidl/fuchsia.ui.composition/flatland.fidl)

## Synthesis and reading order

```mermaid
flowchart TD
 A[Xilem or Slint frontend] --> B[BeOS and AppKit execution]
 B --> W[Masonry Flutter WPF widget engine]
 W --> R[WebRender and Qt Quick graphical scene]
 R --> C[Flatland and Core Animation composition]
 C --> G[WebGPU-inspired graphics API]
 G --> H[VideoCore and HVS]
```

Three independently usable retained APIs: widgets, graphical scene, system composition. Essential: embedding, atomic transactions, persistent ownership, constraint layout, controlled mutation and independent coordinate systems. High priority: commands, window messaging, property metadata, render isolation and animation. Later: optional reconciliation, reactive frontend refinements and tiled caching. Reading order: Flatland, Masonry, WebRender, Core Animation, Flutter, BeOS, WPF, AppKit, Qt Quick, Slint/Xilem. These are architectural hypotheses, not benchmark results or literal ports.
