# ADR 0009 — Transactional reactive bindings

Accepted on 2026-12-16 for [phase 5](../plan/05-reactive-bindings.md).

## Decision

Keep signals, computations and dynamic subscriptions in a standalone
`syna-reactive` crate. Each `syna-world` world owns its graph and connects
it to typed properties. This keeps UI and storage dependencies out of the
graph. The `syna-core` layout driver commits before consuming journals.

Use typed world-local handles and pure, fallible closures. Track actual
reads and replace subscriptions on successful commit. A binding occupies
the local slot defined in [ADR 0007](0007-typed-properties.md). Literal
writes, reset and clear replace it. Unbinding resumes inheritance.

## Consequences

Batch writes until explicit commit or layout update. Publishing each
computation immediately could expose inconsistent inputs in a diamond.
Stage derived values and dependencies together. Missing sources, cycles
and evaluation failures report a path and leave committed outputs and
surviving subscriptions intact. Keep source edits available for correction.
Retry after mutation and avoid repeated evaluation while idle.
