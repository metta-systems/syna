# ADR 0007 — Typed properties and tracked mutation

Accepted on 2026-12-16.

## Decision

Keep [generic descriptors and resolution](../../../crates/syna-world/src/property/mod.rs) in `syna-world`. Define [text style, tooltip metadata and pass flags](../../../crates/syna-core/src/style.rs) in `syna-core`. Group related fields in a component and let each field specify its own validation, equality, inheritance and affected passes.

Use explicit static descriptors registered by `Component::register_properties`. The world registers them on first mutation. Reads can use descriptor defaults before a store exists. This keeps registration with the component and leaves derive macros for later. Property identity combines the process-local component type and field name. Keep these IDs out of IPC and persisted data.

## Resolution and consequences

Resolve each field from its local literal, then logical ancestors, then the theme, then its default. Reset bypasses inheritance and follows the theme or default. Clearing restores normal resolution. A future binding occupies the local value's place.

Whole-component edits validate before publication. Reject non-finite font sizes. Record source transitions even when the effective values compare equal, and schedule visual passes only for changed values. Optional metadata can become available or disappear without triggering paint.

The [phase 3 walkthrough and measurements](../plan/03-properties.md) cover reparenting, reset, override boundaries and the cost of theme propagation.
