# 0114 — Author Uvvy visuals in native Syna descriptors

Accepted 2026-12-27 · [Phase 48](../plan/48-uvvy.md) · [D6](../plan/48-uvvy-decisions.md)

Use native Syna retained components with editable `.syna` descriptions for
visual composition. Rust owns behavior, typed component contracts and
virtualization. Hardcoded visual trees would slow layout iteration and the
Flutter adapter would introduce a second authoring layer.

Follow [declarative identity](0047-declarative-composition.md), the
[shared mounting path](0050-unified-mount.md), [component contracts](0052-component-contracts.md)
and [development reload](0067-development-reload.md). Exercise live edits
to a visible card and a recycled one. Preserve compatible keyed state,
reject invalid changes atomically and omit file watchers from production.
