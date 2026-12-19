# 0050 — One declarative mounting path

Accepted 2026-12-19 · Phases [32.2](../plan/32.2-unified-composition.md) · [32.3](../plan/32.3-reactive-composition.md) · [32.6](../plan/32.6-markdown-migration.md)

**1A.** Extend the [registry and screen](../../../crates/syna-declarative/src/mount.rs) to consume one validated plan from parsed or generated descriptions. Fold [template](../../../crates/syna-declarative/src/template.rs) features into that compiler. Preserve compatible keyed state and one lifecycle for each mounted instance.

Replacing the registry would discard existing signal and lifecycle integration. Maintaining two renderers would duplicate validation and reconciliation. Use the existing toolbar and the reader to verify equivalent behavior during migration.
