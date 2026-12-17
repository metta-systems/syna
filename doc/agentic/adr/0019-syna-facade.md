# ADR 0019 — Syna application crate

Accepted on 2026-12-17 as an extension of the [Cargo workspace](0003-cargo-workspace.md).

Provide [`syna`](../../../crates/syna/src/lib.rs) as the application entry point. Keep the workspace root virtual and the underlying crates independently usable. Re-export each Syna crate under its short name so applications can reach the original types without wrappers.

The prelude and crate root expose common UI types. Use `Button` for the widget, `PointerButton` for an input button and `InputEvent` for window input. Keep renderer feedback under `syna::render::Event`.

The [headless example](../../../examples/counter/Cargo.toml) uses default features. Enable `render` for CPU rendering and `wgpu` for CPU and GPU rendering. The [windowed example](../../../examples/counter-window/Cargo.toml) owns winit and its fonts. Backend selection stays independent of the windowing system.
