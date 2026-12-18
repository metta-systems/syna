# 0043 — Keyboard navigation and reading mode

Accepted 2026-12-19 · [Phase 30](../plan/30-keyboard-navigation.md)

## Decisions

1. **1A** — Tab visits document links in source order. At either boundary the component returns control to the [window dispatcher](0014-input-dispatch.md). Preserve wrapping for existing link-only callers. Shift+Tab reverses traversal, including under RTL.
2. **2A** — The outline has one Tab stop. Up and Down move a cursor keyed by heading identity independently of document scroll. Enter activates the selected heading.
3. **3A** — Tab leaves the editor without committing or discarding selection. Restore the caret on return. Keep application-specific Enter behavior and defer to composition under [ADR 0024](0024-editor-commands.md).

## Screen readers

The user suggested adapting navigation when a screen reader is running. Keep Tab order and command bindings predictable. In the macOS host use [VoiceOver status](https://developer.apple.com/documentation/appkit/nsworkspace/isvoiceoverenabled) at arrow-key dispatch for document reading and table movement. Tree activation alone can come from other clients. [ADR 0044](0044-accessibility-preferences.md) supersedes the adapter activation fallback with explicit unknown status. Never gate the accessibility tree on detection.
