# ADR 0008 — Incremental layout and deterministic scheduling

Accepted on 2026-12-16.

## Decision

Place constraints, measurement caching, geometry and arrangement helpers in [syna-layout](../../../crates/syna-layout/src/lib.rs). Keep [generic worklists and scheduling](../../../crates/syna-world/src/schedule.rs) in syna-world. The [UI driver](../../../crates/syna-core/src/layout.rs) in syna-core maps tracked properties, including label text, and hierarchy edits to passes.

Parents supply minimum and maximum sizes. Each child chooses a constrained measurement and the parent places it. A boundary can stop upward invalidation only when every result consumed above it remains stable, including external size, baseline and intrinsic metrics. The prototype's fixed viewport exposes only its own size. Changing that size still invalidates ancestors.

Use serial passes in dependency order. Deduplicate pending work by entity and pass. Clear the queued bit before processing so another invalidation can schedule a later visit. Retry earlier passes before publishing. Report the pending entity, pass and round count if processing fails to converge. The prototype allows 32 rounds.

The caller supplies monotonic time and owns waiting. An idle driver requests no deadline. The layout driver consumes the world's property and structural journals, so use one driver per world.

## Consequences

The headless example and reference checks can replay identical inputs. The first implementation keeps two constraint variants per node and uses deterministic text metrics. [Phase 4 measurements](../plan/04-layout-and-scheduling.md) compare sparse queues with a dense scan. Profile queue overhead and independent computation separately before adding parallel execution.
