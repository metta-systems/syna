# ADR 0015 — Retained widgets

Accepted on 2026-12-17 for [phase 10](../plan/10-widgets.md).

## Decision

Build typed handles once in `syna-widgets`, using `syna-core` and `syna-input`. Update retained entities with properties and bindings. Deliver activation to application code as an action identifying the button. Store semantic role, name, state and available actions on entities.

Resolve typed style properties in descending priority of disabled, pressed, hovered and normal. Draw focus independently so pointer feedback preserves keyboard focus indication.

## Consequences

The logical subtree owns widget lifetime. The application owns signal changes and can test actions without callbacks stored in the tree. Reuse fixed rows until [phase 11](../plan/11-flexible-layout.md). Defer declarative reconciliation, platform accessibility adapters and animation. Keep scene extraction and window dependencies outside the widget crate.
