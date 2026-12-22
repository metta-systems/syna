# ADR 0092 — Rust declarative macros

Accepted 2026-12-22 for [phase 42](../plan/42-rust-macros.md).

- **1A.** Offer Dioxus-style `rsx!` and Leptos-style `view!` over Syna components, keyed identity, bindings and commands.
- **2C.** Support a declarative subset first, then native Rust expressions and callbacks with Syna dependency tracking and lifetimes.
- **3A with dialect names.** Use optional `syna-ui-dioxus` and `syna-ui-leptos` procedural macro crates. Name future adapters after the dialect since other frameworks also use `view!`. Reuse upstream parsers on the compilation host. Share lowering through Syna's document model.

## 42.3 — Screen-owned Rust bindings

Accepted 2026-12-22, option A. Keep pure declarations as ordinary documents.
Inline Rust closures travel alongside the document into mount or reconciliation.
Each screen owns its subscriptions and callbacks. Validate a candidate before
replacing the live bindings. Release captures on replacement and unmount.
Registries remain shareable across independent instances.
