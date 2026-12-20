# ADR 0073 — Incremental geometry publication

Accepted 2026-12-20 for [phase 35.4.1](../plan/35-resource-optimization.md#incremental-publication).

The user requested incremental extraction and input updates after a local reparent visited 100k entities twice. Extend [scene extraction](0013-scene-extraction.md) and [incremental UI](0021-incremental-ui.md) with one shared change set per geometry revision.

Layout retains the previous entity order and publishes changed preorder spans plus removed handles. Comparing order on structural edits costs a linear scan and one handle per entity. It covers crossed siblings while explicit subtree invalidation covers moves that preserve position. Consumers process parents first and rebuild if they miss a revision. This bounds history while allowing independent consumers.

Input maintains normal and overlay targets separately. Interactive changes and full geometry updates rebuild input. On a nonstructural full resize with sparse visuals, extraction visits retained roles plus scheduled paint and label changes. Validate against fresh scenes and hit tests before interpreting timing results.
