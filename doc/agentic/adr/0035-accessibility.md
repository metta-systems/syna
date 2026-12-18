# ADR 0035 — Framework accessibility and the AccessKit backend

Accepted 2026-12-18 for [phase 27](../plan/27-accessibility.md).

## Decision

**1A.** Put the portable semantic model in `syna-a11y`. Put AccessKit translation and host integration in `syna-a11y-accesskit`. Expose the portable API through `syna` and keep the backend optional. Core, widgets and document components must work without AccessKit, winit or AppKit. A future Vesper backend can consume the same semantics.

**2A.** Use ECS semantic properties for ordinary controls. Allow a component to supply a custom subtree when semantic children differ from mounted entities. A provider owns its local identities and action handling. Syna composes providers within a window, resolves focus and routes requests to the correct live owner. A universal widget trait is unnecessary.

## Ownership

- `syna-widgets` supplies the default semantics for standard controls, editors and keyed lists.
- `syna-markdown-view` supplies document structure, text, selections, links, tables and reading navigation for each mount.
- `syna-a11y-accesskit` translates roles, bounds, text positions and actions. Isolate platform workarounds and native tests here, including the [macOS table behavior](0034-markdown-tables.md#macos-adapter-compatibility).
- Applications own window lifetimes, content, accessible names for custom controls, bindings and command policy. They attach the backend and forward events. They do not reconstruct widget trees or allocate platform IDs.

This revises the host responsibilities in [ADR 0022](0022-accessible-list.md) and [ADR 0030](0030-markdown-view.md). The [inspector](0033-inspection.md) observes the shared tree without becoming its producer.

## Rationale

The two examples independently encode text offsets, focus, identities and actions. Their window-wide constants collide when two copies of a component share one window. Putting AccessKit types directly in widgets would couple portable code to a backend. Requiring every control to implement a trait would duplicate existing ECS metadata. The chosen design adds a translation boundary that needs separate portable, backend and native tests.
