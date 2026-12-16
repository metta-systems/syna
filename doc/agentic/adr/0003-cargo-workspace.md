# ADR 0003 — Cargo workspace

Accepted on 2026-12-16.

## Decision

Use a virtual Cargo workspace from [phase 1](../plan/01-entity-storage.md) onward. Syna will span many crates. Keep the root for workspace configuration, the core library in `crates/syna-core` and the counter in a separate binary package at `examples/counter`.

The counter consumes the public API as an independent application. Its dependencies can evolve separately from the library. Run it from the root with `cargo run -p counter`.

## Consequences

Keep the lockfile and shared package settings at the workspace root. Each member declares its own dependencies so the headless prototype can build independently of future windowing and GPU code. Add members as their responsibilities become clear.
