# 0086 — Provider scopes and selective consumers

Accepted 2026-12-22 for [phase 38](../plan/38-providers.md), extending
[ADR 0078](0078-flutter-crates.md).

- **1A.** Child scopes inherit live parent values. A local override shadows
  the inherited provider. Ordinary writes follow the owner. Removing the
  override resumes inheritance. Resolve event callbacks in the same scope as
  the widget that built them. Copy-on-write would isolate edits unexpectedly.
- **2A.** Cache derived results. Dispose transient entries after the last
  watch leaves, with explicit `#[provider(keep_alive)]` for durable state.
  Avoid cycling resources while replacing a watch. Discard obsolete async
  results and provide a cleanup hook for provider-owned work. Keeping every
  family member indefinitely would retain offscreen data.
- **3B.** Retain consumer build callbacks and refresh affected subtrees on
  provider changes. Use projected equality to skip unrelated updates.
  Keep explicit full rebuilds for structural changes and as a comparison.
  The existing World graph remains responsible for reactive notifications.
