# 0051 — Reactive markup evaluation

Accepted 2026-12-19 · Phases [32.3](../plan/32.3-reactive-composition.md) · [32.6](../plan/32.6-markdown-migration.md)

**2A.** Compile value bindings into the existing reactive graph. Track structural dependencies separately so conditions and keyed repetitions update only affected branches. The [reader](../../../examples/markdown-window-syna/src/reader.rs) currently applies only selected properties after resolving a snapshot.

Full snapshot comparison is a useful correctness and cost baseline. Separate generated update functions would require proving equivalence with a second evaluator. Share semantics across delivery modes and measure binding work on changes and idle frames.
