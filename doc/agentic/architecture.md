# Overall architecture

Syna should be a native retained-mode toolkit, not the system compositor. Three independently usable APIs: widget engine, graphical scene, composition. The proposed internal foundation is a hierarchical reactive ECS (HRECS); application code uses typed handles/builders and optional bindings rather than unrestricted ECS mutation.

![Three worlds](illustrations/worlds.svg)

```mermaid
flowchart TD
  A[Application API / optional declarative frontend] --> U[UI world: behavior, layout, properties, focus, semantics]
  U -->|Immutable scene delta| R[Render world: primitives, spatial tree, GPU resources]
  R -->|Surface and fences| C[Composition world: windows, embedding, animation]
  C --> D[GPU / HVS / display]
  C -->|Input and presentation feedback| U
```

UI world owns logical state. Render world owns graphical state and GPU submission. Compositor owns system surface placement, embedding and presentation. Each has its own entity namespace and storage policy. A surface handle is not an ECS entity or a capability by implication; actual rights must follow Vesper's object model. Independent 3D clients should render to surfaces without using the widget engine. The GPU driver service arbitrates submissions; compositor need not own all rendering.

## Trees and APIs

Logical tree: ownership, behavior, focus, events. Layout tree: constraints and sizes. Visual tree: transforms, clips, primitives and order. Semantic tree: accessibility. Composition tree: cross-process surfaces. Share logical/layout structure until divergence requires separate relationships. Tooltips and popups can be logically owned by a control but visually hosted in an overlay.

Input: compositor routes to client surface; client hit tests, capture/target/bubble, focus, pointer capture, gestures and IME. Commands are separate from raw input; responder chain can differ from visual tree. Presentation-state hit testing needs a defined policy for renderer-owned animations.

Layout: constraints down, sizes up, parents position. Start row, column, stack, grid, padding, align, flex, scroll and virtual list; avoid a general solver. Paint produces retained primitives or display lists, not GPU calls. Start rects, rounded rects, paths, images, glyph runs and embedded surfaces. Use glyph atlas and analytic primitives; do not require compute-heavy vector rendering on initial VideoCore hardware.

## Core invariants

- Single authoritative owner for each world; no shared mutable ECS across threads.
- Stable generational identities; no stale-handle aliasing.
- Ordered acyclic hierarchy, explicit lifecycle and ownership rules.
- No UI work while idle unless an animation, event or external request requires it.
- Render changes become visible only at committed transaction boundaries.

Proposed crates: ui-core, ui-layout, ui-scene, ui-render, ui-text, ui-input, ui-reactive, ui-widgets, ui-theme, ui-platform and facade ui. Names and boundaries are provisional.
