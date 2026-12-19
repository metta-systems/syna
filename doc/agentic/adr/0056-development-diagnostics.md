# 0056 — Validation, recovery and development diagnostics

Accepted 2026-12-19 · Phases [32.2](../plan/32.2-unified-composition.md) · [32.6](../plan/32.6-markdown-migration.md)

**7A+C+B (development).** Validate the full candidate before mutating live state. Preserve the last successful tree on failure. Development mode must also provide visible, accessible diagnostic placeholders with source locations and repair guidance.

A placeholder must never replace a working subtree on a rejected update. Show diagnostics separately when a working screen exists. On initial failure show a safe diagnostic surface. Keep invalid commands and partial subscriptions out of the live UI. Production reports structured errors without development visuals.

Failing the whole process loses editing state. Silently keeping the old tree hides errors. Test first load, failed replacement, correction and removal of diagnostics. Phase 34 will reuse this behavior for file changes.
