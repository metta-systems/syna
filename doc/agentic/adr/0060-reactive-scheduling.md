# 0060 — Explicit reactive flush and component scheduling

Accepted 2026-12-19 · [Phase 32.3](../plan/32.3-reactive-composition.md) · [Reactive markup](0051-reactive-markup.md) · [Outputs](0053-component-outputs.md)

**1B+A.** Expose `Screen::flush` independently of `update_components`. A host can resolve structural changes before restoring focus, querying handles or updating a dependent screen. Keep `update` as a convenience that flushes before and after a single component tick. A second flush publishes changes from that tick without advancing animations again. Check idle evaluations and compare explicit scheduling against the convenience path.

**2.** Extend the [existing contract](0058-trait-registration.md) with typed output identifiers shared by descriptor and instance. Bind each to a signal or ECS property on mount. Keep ECS details outside syna-contracts. Avoid application model copies and repeated type declarations. Verify document word count and edit mode through markup.

**3A.** Observe a host-owned keyed collection. Support insertion, movement, editing and removal in a visible slice. Preserve compatible entities and reject duplicate keys before applying changes. A full snapshot remains useful as a reference but would rebuild unaffected rows. Measure both paths.
