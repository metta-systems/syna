# Phase 31 — Component authoring

[ADR 0100](../adr/0100-xtask.md) covers the dependency check and diagram generator.

[Host plan](../implementation-plan.md#31-component-authoring) · [ECS composition](../adr/0022-accessible-list.md) · [Editing](../adr/0024-editor-commands.md) · [Markdown ownership](../adr/0030-markdown-view.md) · [Shared accessibility](../adr/0044-accessibility-preferences.md)

See [phase 31.1](31.1-shared-editing.md) for the application authoring and shared editor checks.

## Component contract

[ADR 0045](../adr/0045-text-field.md) selects a separate [text field](../../../crates/syna-text-field/src/lib.rs) using public subcrate APIs directly under [ADR 0094](../adr/0094-crate-dependencies.md). The [authoring guide](../../component-authoring.md) is compiled as a doctest. The existing public API supported mounting, placement, inherited properties and teardown. We added shared editor semantics to avoid duplicating selection conversion.

## Ownership audit

- [Chat](../../../examples/list-window/src/chat/editing.rs) retains the draft while labels recycle. The application supplies the message key, session identity, localized name and save policy. Syna handles list positions, menu semantics and editor text runs.
- [Markdown](../../../examples/markdown-window-ecs/src/reader/find.rs) uses a mounted single-line field. Ctrl+F or Cmd+F opens Find. Enter searches forward in the case-sensitive Markdown source and wraps. Escape returns to the document. MarkdownView retains document reading, block layout and source mapping.
- [EditorSemantics](../../../crates/syna-widgets/src/accessibility.rs) projects bounds and converts Unicode selections and edit requests for both uses. The field owns caret reveal and standalone scrolling. Shared preferences remain in syna-a11y. Platform detection stays in the backend.

## Verification

- `cargo test -p syna-text-field` exercises both teardown orders, survivor focus, history and semantic identity, inherited color and locale changes, stale graph edges and delayed requests after remount. It also checks wrapped scrolling, pointer selection, IME, clipboard and grapheme positions.
- `cargo test -p list-window -p markdown-window-ecs --all-features --bins` covers recycled chat rows and a Find replay that cycles matches, restores focus and preserves the source.
- Run [workspace validation](README.md#validation-across-phases), `just l10n` and `just headless`. Live screen reader checks remain [open](30-keyboard-navigation.md#native-checks-still-open).
