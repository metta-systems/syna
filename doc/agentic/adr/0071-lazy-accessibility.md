# ADR 0071 — Lazy accessibility providers

Accepted 2026-12-20 for [phase 35.1](../plan/35-resource-optimization.md#lazy-providers). Extends [ADR 0035](0035-accessibility.md).

Choose a portable provider API and let backends decide how to materialize content. Keep the mechanism in `syna-a11y`, the native projection in `syna-a11y-accesskit` and document behavior in `syna-markdown-view`. Application packages need no special handling.

- `LazyProvider` requests visible indices, neighboring items and pinned targets in logical order. The default keeps up to 64 items complete and includes two neighbors on each side for larger sets. Window owners may select `Materialization::Complete` when a client needs exhaustive enumeration.
- Reading mode retains focused blocks and links. Overscan targets accept focus and scroll requests. A virtualized document range and heading enumeration cover the materialized subset. Full enumeration incurs the original scaling cost.
- `LazyLines` represents an editor with one source string, line offsets and sparse geometry. AccessKit's text consumer uses run boundaries for line navigation and sums run lengths for UTF-16 offsets. Combining unrelated lines in one native run would break those operations. Stream every line on first publication, reset or scale change. [Phase 35.2](../plan/35-resource-optimization.md#structural-edits-and-mode-changes) preserves native IDs for matching prefix and suffix lines across line-count changes. Republish the parent’s ordered children, new runs and affected geometry. Retire removed IDs and resolve retained IDs to their current local line keys.
- Inspector snapshots and headless captures can request complete concrete runs. Full snapshots and the native consumer can still require memory proportional to line count. The portable tree keeps no separate node per editor line.

See the [component authoring guide](../../component-authoring.md#lazy-accessibility) for the public contracts.
