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

![Property resolution](illustrations/properties.svg)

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
