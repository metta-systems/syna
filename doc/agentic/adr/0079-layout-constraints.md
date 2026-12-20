# ADR 0079 — Two-axis child measurement

Accepted 2026-12-20 for [phase 37.0](../plan/37-flutter-catalog.md). Extends [ADR 0008](0008-layout-and-scheduling.md) and [ADR 0029](0029-independent-layouts.md).

Replace width-only child requests throughout the shared layout protocol. The thumbnail experiment showed that a row with a fixed width can require different child widths as its height changes. Final clipping cannot recover space already allocated to a sibling. A separate Flutter-only measurement path would duplicate scheduling and caching.

Use Syna’s existing `Constraints` for both the algorithm’s incoming bounds and each child request. Keep minimums finite and allow unbounded maxima. Retain the name `BoxConstraints` for a future Flutter adapter alias. Each layout algorithm owns its child policy. Intrinsic queries start unbounded. The driver supplies tight bounds when arranging an allocated container. Text still wraps by width and clips to the allocated height.

This breaks external `LayoutAlgorithm` implementations and `Flex::solve` callers. See the [external algorithm test](../../../crates/syna/tests/layouts.rs) for migration. Inspectors receive both ranges in `LayoutEvent::Measured` and `Record::measured_constraints`. The two-entry preferred cache now keys on all four bounds. Test reuse independently from paragraph shaping.
