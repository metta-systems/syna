# 0094 — Keep the Syna facade at the application boundary

Accepted 2026-12-23 · [Phase 31](../plan/31-component-authoring.md)

Applications should prefer a single `syna` dependency when its re-exports cover
their needs. Add a specialized crate directly when the facade lacks an API.

Every `syna-*` library declares the subcrates it uses directly. This includes
optional, target-specific, build and development dependencies. Keep test-only
dependencies under `[dev-dependencies]` and enable required features explicitly.

Using the facade inside libraries hides feature requirements and can create
dependency cycles when the facade later re-exports those libraries. This
supersedes only the facade requirement in [ADR 0045](0045-text-field.md).
The text field remains a separate component using public APIs.

Run `just check-deps` to check all declarations, including renamed dependencies.
Run `just crates` to refresh the [diagram](../../crates.md) after changing them.
