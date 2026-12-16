# Phase 3 — Property descriptors and tracked mutation

[Plan](README.md) · [Ordered forest](02-ordered-forest.md) · [Property research](../property-system.md)

**Goal** — Change a container’s font size while preserving a label’s local override and reporting exactly which values changed.

## Implementation steps

1. Implement typed field descriptors in `property/descriptor`. Start with size and colour on one text style component. Describe validation, equality, defaults, inheritance and affected passes for each field.
2. Register descriptors in `property/registry`. Address instances by live entity and property ID. Keep local IDs out of persisted data and IPC. Exercise registration with a custom tooltip component.
3. Write a precedence table for `property/resolution` covering theme, inheritance, local value, explicit reset and absent component. Reserve a place for a phase 5 binding. Track both the effective value and its source.
4. Route field writes, whole-component edits, insertion and removal through tracked access. Compare old and new effective values. Separate availability and source changes from changes that require visual work.
5. Recompute inherited values after ancestor edits and reparenting. Stop at an override only where descendants cannot depend on the old source. Emit a change list that phase 4 can turn into queued work.

## Acceptance and measurements

- [ ] Compare resolution against a fresh ancestor walk. Override a label, edit its parent, move the label, then clear the override and check the new inherited value.
- [ ] Verify colour affects paint, while size also affects shaping and measurement. Repeating an equal write emits no visual work. Invalid writes preserve the previous value.
- [ ] Insert and remove custom metadata and observe its consumer without repainting a hidden tooltip. Check whole-component edits and equal values from different sources.
- [ ] Measure an inherited theme change at several override densities. Count visited descendants and actual changes.

**Open decisions for [ADRs](../adr/README.md)** — How should fields be grouped and registered? Which tree and precedence rules govern inheritance and reset? How should equality handle NaNs and resource revisions?
