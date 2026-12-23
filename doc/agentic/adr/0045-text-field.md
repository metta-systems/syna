# 0045 — Reusable text field

Accepted 2026-12-19 · [Phase 31](../plan/31-component-authoring.md)

1. **1A** — Build an editable text field. It exercises selection, composition and accessible actions more thoroughly than a stepper.
2. **2A** — Keep `syna-text-field` separate, depending on the public `syna` facade. [ADR 0094](0094-crate-dependencies.md) supersedes this dependency choice. Use the [existing ECS composition model](0022-accessible-list.md). Avoid a mandatory widget trait.
3. **3B** — Support single-line horizontal scrolling and multiline wrapping, vertical scrolling and caret reveal together. The host chooses [Enter and commit bindings](0024-editor-commands.md).

Use the same editing and presentation state for a recycled chat label and a standalone field in the Markdown host. The list owns message keys, sessions and outer scrolling. Markdown retains its [source mapping and block model](0030-markdown-view.md). Share text semantics and selection conversion under [ADR 0044](0044-accessibility-preferences.md).
