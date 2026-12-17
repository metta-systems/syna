# ADR 0021 — Reuse input geometry and schedule dirty widgets

Accepted on 2026-12-17 for [phase 15](../plan/15-incremental-ui.md).

## Decision

Use revision counters and dirty worklists. Keep the existing Dispatcher::commit call. The user chose automatic invalidation over passing explicit change sets or asking callers to invalidate caches manually.

- [World](../../../crates/syna-world/src/lib.rs) exposes a per-component write revision. Count successful replacements, including equal writes, and removals through despawn. This covers direct edits to Interactive outside the property system.
- [Layout](../../../crates/syna-core/src/layout.rs) assigns a fresh geometry revision after changes to placement, order, hit properties or the presence of a background anchor. Pending hit edits prevent reuse. A different layout driver gets a distinct revision.
- [Dispatcher](../../../crates/syna-input/src/lib.rs) reuses its published nodes and target order when geometry and Interactive revisions match. Recheck occlusion after captured movement. Keep focus, capture and keyboard state in the dispatcher under [ADR 0014](0014-input-dispatch.md).
- [Ui](../../../crates/syna-widgets/src/lib.rs) collects changed properties, interaction targets, new controls and active transitions. Resolve binding outputs before reading property changes. Publish sampled offsets before hit testing and style controls after resolving hover.

## Consequences

Changing the color of an existing fill skips input publication. Geometry changes and interaction writes still trigger full publication. This avoids a second spatial index and preserves a simple reference path. Revision comparisons assume the existing one-world-per-layout contract.

Keep eager binding evaluation for now. Clipping alone cannot establish whether a consumer contributes to layout, semantics or another binding. Use the measured costs to evaluate virtualization and future demand-driven evaluation separately.
