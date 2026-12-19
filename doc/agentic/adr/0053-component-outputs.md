# 0053 — Observable component outputs

Accepted 2026-12-19 · Phases [32.3](../plan/32.3-reactive-composition.md) · [32.4](../plan/32.4-component-capabilities.md) · [32.6](../plan/32.6-markdown-migration.md)

**4A.** Expose read-only typed component outputs backed by ECS properties or signals. Resolve references such as `document.words` directly. Keep explicit host models available for application-owned state. Preserve the command boundary in [ADR 0049](0049-markdown-language.md).

Mandatory model mirrors duplicate state, as seen in the [reader bindings](../../../examples/markdown-window-syna/src/reader/markup.rs). General two-way writes would require conflict and cycle policies. Verify output changes without frame polling or app-side synchronization.
