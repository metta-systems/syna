# ADR 0029 — Independent layout algorithms and attached properties

Accepted on 2026-12-17 for [phase 22](../plan/22-layout-containers.md). This updates the crate boundary in [ADR 0016](0016-flex-layout.md) and builds on [typed properties](0007-typed-properties.md) and [incremental layout](0008-layout-and-scheduling.md).

## Decision

Choose A, an open [layout protocol](../../../crates/syna-layout/src/lib.rs). Give each algorithm its own crate by default. Flex, grid, stack and absolute positioning depend on the shared geometry and measurement protocol. Adding another algorithm requires no change to core or the existing layout crates.

Use ECS properties as the default interface. A container selects one algorithm through `LayoutStyle::CONTAINER`. Its direct children can carry several independent placement values. The parent reads only the type declared by its algorithm. For example, a flex column can occupy a cell in a grid.

```rust
world.set(panel, LayoutStyle::CONTAINER, grid.into())?;
world.set(column, Attached::<GridPlacement>::VALUE, GridPlacement::cell(0, 1))?;
world.set(column, LayoutStyle::CONTAINER, Flex::default().into())?;
```

Framework adapters may expose their own traits, functions and builders that write these properties. Widgets have no obligation to implement a layout-specific trait. A closed enumeration would require central edits for third-party layouts.

## Consequences

- Keep validation, bindings and property identity in the ECS. Preserve placement on reparenting and ignore inactive placement changes during layout.
- Keep traversal, cache invalidation, clip propagation and geometry publication in the driver. Algorithms supply a local slot per direct child and can request repeated width-dependent measurements.
- Use `LayoutStyle::LIMITS` for window sizing and `ROW_HEIGHT` for variable viewports. Both work independently of flex.
- Exercise an [external algorithm and mixed containers](../../../crates/syna/tests/layouts.rs) in the facade's integration tests.
