# ADR 0024 — Portable editing sessions and application key bindings

Accepted on 2026-12-17 for [phase 19](../plan/19-text-editing.md).

## Decisions

1. **Separate editing crate.** [syna-edit](../../../crates/syna-edit/src/lib.rs) owns a draft, selection, undo and redo history, and transient composition. It accepts shared [commands](0023-overlays-and-commands.md) and typed editor operations. [syna-text](../../../crates/syna-text/src/editing.rs) supplies cursor geometry from the shaped paragraph. [EditorView](../../../crates/syna-widgets/src/editor.rs) presents it on a retained label. The window adapter supplies clipboard and input services.
2. **Keyed inline session.** The application holds a draft by stable message key outside its transient row. Unmounting releases the view entity and its subscriptions. Remounting restores the draft and selection. Deleting the owner ends the session. Committed changes stay in the demo model for the process lifetime.
3. **Application-owned bindings.** The user explicitly left the meaning of Enter to each use case. Applications may map it to `Command::Custom(Edit::Commit)`, `Command::Custom(Edit::Newline)` or another action. The line policy is independent. A single-line editor disables newline insertion, flattens pasted breaks to spaces and scrolls horizontally. Multiline controls accept breaks and wrap. The chat sample uses Enter to commit, Shift+Enter to insert a break and Escape to cancel.

## Consequences

The application decides how to persist a commit. IME commit replaces the selection within the draft, leaving the session open. Preedit never enters history. Host key handling defers to active composition. Unexpected clipboard failure leaves the draft unchanged.

Selection endpoints are UTF-8 byte positions with visual affinity at wraps. Accessibility converts between those positions and text-run character indices. Layout cache eviction and width changes cannot mutate a cursor map still held by an editor.
