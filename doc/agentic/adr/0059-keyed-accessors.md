# 0059 — Automatic typed access by key and component name

Accepted 2026-12-19 · [Phase 32.2](../plan/32.2-unified-composition.md) · [Markdown migration](../plan/32.6-markdown-migration.md) · [Identity](0047-declarative-composition.md)

**3B with a naming rule.** Generate snake_case Rust accessors for literal keys using the key followed by the markup type. Examples include `save_button()` and `document_markdown_view()`. Avoid a second export attribute and a separate hand-written Rust interface. Use the same typed lookup for runtime descriptions.

Keys remain local to siblings. The existing [two-row test](../../../examples/declarative/src/tests.rs) has a label named `name` under each row. A type suffix distinguishes different component types but cannot distinguish those two labels.

The implementation emits one method per exact pair. It reports ambiguity for multiple live matches and supports lookup under a specific parent. Distinct pairs whose Rust spellings normalize alike get deterministic numeric suffixes. Dynamic row IDs use runtime lookup. Test normalized names, repeated pairs, type mismatches and access after moving a control.
