# 01 — Retained-mode UI design

Reconstructed from the initial conversation summary, not a verbatim transcript. Proposed design for Metta/Vesper, not an accepted specification.

## Separation of concerns

A native UI subsystem should distinguish widget behaviour, graphical appearance, rendering and system composition. A widget tree owns interaction, layout, focus and accessibility; a visual tree describes appearance, transforms and clipping; a render scene describes paths, glyphs, images and materials; the system composition tree manages surfaces, windows and overlays. Applications render independently into capability-backed surfaces rather than sending all widget operations to a central server.

```mermaid
flowchart TD
 W[Widget tree] --> V[Visual tree]
 V --> R[Render scene]
 R --> S[Surface and fence]
 S --> C[System compositor]
 C --> D[GPU or display controller]
```

![Worlds](../illustrations/worlds.svg)

## Persistent objects and ownership

Prefer generational arenas to a pervasive `Rc<RefCell<dyn Widget>>` graph. An early sketch (superseded in part by the ECS investigation):

```rust
struct Ui {
    widgets: Arena<WidgetNode>,
    visuals: Arena<VisualNode>,
    root: WidgetId,
    dirty: DirtySet,
}
struct WidgetNode {
    parent: Option<WidgetId>,
    children: Vec<WidgetId>,
    widget: Box<dyn Widget>,
    layout: LayoutState,
    flags: DirtyFlags,
}
trait Widget {
    fn event(&mut self, cx: &mut EventContext, event: &Event);
    fn layout(&mut self, cx: &mut LayoutContext, constraints: Constraints) -> Size;
    fn paint(&mut self, cx: &mut PaintContext);
    fn semantics(&self, cx: &mut SemanticsContext);
}
```

Restricted contexts prevent uncontrolled mutation. Paint updates retained graphical content rather than directly issuing GPU commands. Distinguish layout, paint, composite, semantics and hit-test invalidation. An unchanged application should not need continuous rendering.

## Layout

Constraints flow down, sizes flow up, parents position children. Start with row, column, stack, grid, padding, alignment, flex, scrolling and virtual lists. Cache measurement and use boundaries where parent sizing does not depend on internal changes. Avoid a general constraint solver initially.

## Retained graphical scene

```rust
struct VisualNode {
    transform: Affine2D,
    opacity: f32,
    clip: Option<ClipId>,
    content: Vec<Primitive>,
    children: Vec<VisualId>,
}
enum Primitive {
    Rect(Rect), RoundedRect(RoundedRect), Path(PathId),
    Image(ImageId), GlyphRun(GlyphRunId), Surface(SurfaceId),
}
```

Begin with analytic GPU primitives, glyph atlases and cached textures; do not require a compute-heavy vector renderer such as Vello for initial VideoCore support. Retained primitives and display lists can coexist. Keep graphical scene usable independently of widgets.

## Input and commands

Compositor routes input to the window. Client hit tests and dispatches capture, target and bubble phases. Support focus, pointer capture, gestures and IME. Commands are semantic actions rather than raw key events. Accessibility should have an independent representation where necessary.

## Application API

Persistent widget objects with optional reactive properties, rather than mandatory reconstruction every frame. Illustrative builder API:

```rust
let counter = State::new(0);
let label = Label::new(counter.map(|n| format!("Count: {n}")));
let button = Button::new("Increment")
    .on_click(counter.action(|n| *n += 1));
```

Typed properties and themes should be available without requiring a declarative DSL.

## Execution and capability model

UI thread owns behaviour, events, layout and scene updates. Render worker owns graphical scene and GPU submission. Compositor receives surface and fence and manages desktop composition. Atomic transactions avoid partially updated scenes. Illustrative rights: PRESENT, EMBED, TRANSFORM, READBACK; these are not verified Vesper rights. Hybrid composition allows clients to expose independently composable layers without making the compositor a widget renderer.

```mermaid
sequenceDiagram
 participant U as UI thread
 participant R as Render worker
 participant C as Compositor
 U->>R: Committed scene update
 R->>C: Surface + readiness fence
 C-->>R: Presentation feedback
```

## Crates and decisions

Potential crates: ui-core, ui-layout, ui-scene, ui-render, ui-text, ui-input, ui-reactive, ui-widgets, ui-theme, ui-platform and facade ui. Prefer persistent objects, explicit core with optional reactive frontend, retained primitives plus display lists, hybrid composition, typed properties/themes. The compositor protocol is independent of toolkit. See [framework deep dive](02-framework-deep-dive.md) for rationale and [later ECS design](04-hierarchical-reactive-ecs.md) for refinements. All Rust APIs are sketches, not validated against Vesper's object model.
