# ADR 0080 — Widget and provider authoring

Accepted 2026-12-21 for [37.1](../plan/37-flutter-catalog.md), following [ADR 0078](0078-flutter-crates.md).

**1A.** Typed builders produce heterogeneous widget descriptions. Reconcile retained elements by sibling key or position and concrete type. Composite elements can own state without introducing layout entities. Fully generic trees complicate conditional builds.

**2A.** Give closures a fresh event context during dispatch. Capture owned arguments, replace handlers on rebuild and reject actions for removed owners. Evaluate typed application messages separately in the [future workshop](../future-plan.md).

**3A.** Generate typed provider descriptors from functions. Scope identity includes the declaration and its arguments. Begin Riverpod-style reads, watches, derived values, overrides, asynchronous outcomes and invalidation now. Generalize in phase 38. Keep manual descriptors available so the macro remains optional for authors.
