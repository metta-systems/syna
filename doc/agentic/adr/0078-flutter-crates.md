# ADR 0078 — Flutter adapter crates and provider sequencing

Accepted 2026-12-20 for [phase 37](../plan/37-flutter-catalog.md) and [phase 38](../implementation-plan.md#follow-up-sequence). Extends [ADR 0077](0077-flutter-target.md).

**1B.** Keep Flutter widget composition, build context, element identity and ECS integration in `syna-flutters`. Put reusable Ubuntu controls and styling in `syna-yaru`, which depends on the adapter. Keep App Center screens and package models in the single application port. The port tests the adapter. It imposes no second compatibility target.

**2A.** Start `syna-providers` during phase 37. Keep it independent of the Flutter adapter and enable its integration by default in `syna-flutters`. Implement scoped reads, watches, derived values, invalidation, asynchronous results and mock overrides as App Center exercises them. Dispose subscriptions on unmount from the beginning. Use Syna’s reactive graph. Deferring all providers would leave the first port static. Moving all of phase 38 forward would delay feedback from the screens.

Phase 38 generalizes the provider API and tests nested scopes, override isolation and disposal independently of Flutter. The Linux backend remains deferred. Verify that App Center runs on macOS with in-memory providers and that ordinary Syna components remain usable inside the Flutter tree.

**Widget construction, option A.** `row!` and `column!` expand to ordinary typed builders. Keep the explicit constructors usable directly. Both paths share the same child conversion, identity and lifecycle rules.
