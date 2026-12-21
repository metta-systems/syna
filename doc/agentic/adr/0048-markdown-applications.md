# 0048 — Markdown application boundaries

Accepted 2026-12-19 · [Phase 32.1](../plan/32.1-markdown-comparison.md) · [Adapter comparisons](0047-declarative-composition.md)

1. Rename the imperative reference to `markdown-window-ecs`. Use `markdown-window-syna`, `markdown-window-qml`, `markdown-window-slint` and `markdown-window-flutter` as each approach becomes available. Each is a standalone application.
2. Share only toolkit-independent fixtures, source operations, command meanings and comparison expectations in [markdown-common](../../../examples/markdown-common/src/lib.rs). Keep reusable platform hosting in Syna libraries. Each application owns composition, bindings, layout and event routing. Sharing the existing reader implementation would hide differences between approaches.
3. Exercise markup on the real reader to identify missing mechanisms before attempting the larger application. Extend the language incrementally. Review the design and tradeoffs with the user before implementation. Register the document view as a component. Wrapping the entire reader in a custom control would bypass the comparison.
4. **Feature parity, clarified 2026-12-21.** Implement every Markdown demo feature in all supported readers, including runtime and generated modes. Each adapter expresses the implementation in its own idioms. Extend the shared checks alongside the feature and run `just markdown-compare`. See [the split pane](0083-responsive-layouts.md) for an example.

[ADR 0049](0049-markdown-language.md) records the subsequent language decisions.
